use ck_document::LoadProfile;
use ck_format::FourCc;
use ck_io::{snapshot_coherent_within_budget, FileSource, MemorySource, SourceGeneration};
use ck_masters::SourceRevision;
use ck_session::{Phase, Plugin, Session, Target, View};
use std::{fs, path::PathBuf, process::Command};

const MIB: u64 = 1 << 20;
const INSTALLED: [(&str, u64); 4] = [
    ("Fallout4.esm", 330776576),
    ("DLCCoast.esm", 74565260),
    ("DLCNukaWorld.esm", 64313805),
    ("SimSettlements.esm", 25386742),
];
const MOCK: [&str; 4] = ["Root.esm", "East.esm", "West.esm", "Extra.esm"];

struct Input {
    name: &'static str,
    source: MemorySource,
}

fn order<'a>(inputs: &'a [Input], indices: &[usize]) -> Vec<Plugin<'a>> {
    indices
        .iter()
        .map(|&i| Plugin {
            name: inputs[i].name.as_bytes(),
            revision: Some(SourceRevision(1)),
            active: false,
            source: &inputs[i].source,
        })
        .collect()
}

fn check_order(view: &View, expected: &[Plugin<'_>], generation: u64) {
    assert_eq!(view.generation(), generation);
    let plugins = view.registry().plugins();
    assert_eq!(plugins.len(), expected.len());
    for (record, p) in plugins.iter().zip(expected) {
        assert_eq!(record.key.raw_name().as_bytes(), p.name);
        assert_eq!(&record.source_identity, p.source.identity());
        assert_eq!(record.revision, p.revision);
    }
}

fn slots<'a>(view: &'a View, namespace: &str, id: u32) -> &'a [ck_session::Slot] {
    let mut lists = view.forms().iter().enumerate().filter_map(|(i, f)| {
        let slots = view.slots_at(i).unwrap();
        if slots.is_empty() {
            return None;
        }
        let key = &view.registry().form(f.handle).unwrap().stable_key;
        (key.local().raw() == id && key.namespace().canonical_name() == namespace).then_some(slots)
    });
    let found = lists.next().unwrap();
    assert!(lists.next().is_none());
    found
}

fn physical(view: &View, h: ck_session::Slot, namespace: &str, id: u32, kind: &[u8; 4]) {
    let reg = view.registry();
    let v = reg.version(h.target.physical().unwrap()).unwrap();
    let key = &reg.form(v.form_handle).unwrap().stable_key;
    assert_eq!(key.namespace().canonical_name(), namespace);
    assert_eq!(key.local().raw(), id);
    assert_eq!(v.record_type(), FourCc(*kind));
}

fn catalog_anchor(view: &View, namespace: &str, raw: u32) {
    let reg = view.registry();
    let count = reg
        .versions_by_type(FourCc(*b"GRAS"))
        .iter()
        .filter(|&&h| {
            let v = reg.version(h).unwrap();
            if v.raw_form_id() != raw
                || reg.plugin(v.plugin_idx).unwrap().key.canonical_name() != namespace
            {
                return false;
            }
            let key = &reg.form(v.form_handle).unwrap().stable_key;
            assert_eq!(key.namespace().canonical_name(), namespace);
            assert_eq!(key.local().raw(), raw & 0xffffff);
            true
        })
        .count();
    assert_eq!(count, 1, "{namespace} {raw:08X}");
}

fn observed(view: &View, with_mod: bool) {
    let (namespace, id, list, count, kind) = if with_mod {
        ("simsettlements.esm", 0x6349, "kgSIM_AVTester", 523, b"AVIF")
    } else {
        ("fallout4.esm", 0x876, "HC_Rules", 9, b"GLOB")
    };
    let actual = slots(view, namespace, id);
    let rows: Vec<_> = include_str!("ck-1.11.246.tsv")
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|row| row[0] == list)
        .collect();
    assert_eq!(rows.len(), count);
    assert_eq!(actual.len(), count);
    let mut builtins = 0;
    for (index, (slot, row)) in actual.iter().zip(rows).enumerate() {
        assert_eq!(index, row[1].parse::<usize>().unwrap());
        assert_eq!(kind, row[2].as_bytes());
        let local = u32::from_str_radix(row[3], 16).unwrap();
        assert_eq!(slot.raw, if with_mod { local } else { 0x01000000 | local });
        match slot.target {
            Target::Physical(_) => physical(view, *slot, "fallout4.esm", local, kind),
            Target::Builtin(b) => {
                assert!(with_mod && row[5] != "-");
                assert_eq!(b.numeric_id(), local);
                assert_eq!(b.kind(), FourCc(*kind));
                builtins += 1;
            }
        }
    }
    assert_eq!(builtins, if with_mod { 164 } else { 0 });
}

fn verify(view: &View, installed: bool) {
    let n = view.registry().plugins().len();
    if installed {
        catalog_anchor(view, "fallout4.esm", 0x23ad22);
        observed(view, false);
        if n == 1 {
            assert_eq!(view.forms().len(), 1549276);
        } else {
            catalog_anchor(view, "dlccoast.esm", 0x0100d821);
            catalog_anchor(view, "dlcnukaworld.esm", 0x0100b8fe);
            if n == 4 {
                observed(view, true);
            }
        }
    } else {
        assert_eq!(view.forms().len(), n);
        if n == 4 {
            let links = slots(view, "extra.esm", 0x900);
            assert_eq!(links.len(), 3);
            for (slot, (raw, name)) in links.iter().zip([
                (0x800, "root.esm"),
                (0x01000800, "east.esm"),
                (0x02000800, "west.esm"),
            ]) {
                assert_eq!(slot.raw, raw);
                physical(view, *slot, name, 0x800, b"KYWD");
            }
        }
    }
}

fn exercise(inputs: &[Input], profile: LoadProfile) {
    let installed = profile == LoadProfile::FullCompatibleCk111246;
    let mut session = Session::new(2, profile.two_generation_session_budget())
        .with_stage_limits(profile.stage_limits());
    let reader = session.reader();
    let base = order(inputs, &[0]);
    let first = session.load(&base).unwrap();
    check_order(&first, &base, 1);
    verify(&first, installed);
    let indices: Vec<_> = (0..inputs.len()).collect();
    let original = order(inputs, &indices);
    let pending = session
        .stage_incremental(&first, &original, |_| true)
        .unwrap();
    check_order(&reader.current().unwrap(), &base, 1);
    let published = pending.commit().unwrap();
    drop(first);
    check_order(&published, &original, 2);
    verify(&published, installed);
    let same = || {
        let current = reader.current().unwrap();
        check_order(&current, &original, 2);
        assert_eq!(
            current.registry().session_generation(),
            published.registry().session_generation()
        );
    };
    let missing = order(inputs, &indices[1..]);
    let err = session
        .stage_reload(&published, &missing, |_| true)
        .err()
        .unwrap();
    if installed {
        assert_eq!(err.phase, Phase::Links);
        assert_eq!(err.detail, "missing base");
    } else {
        assert_eq!(err.phase, Phase::Masters);
        assert!(
            err.detail.contains("MissingMaster")
                && err
                    .detail
                    .contains(&format!("master_raw: {:?}", b"Root.esm\0")),
            "{err:?}"
        );
    }
    same();
    let mut bad = order(inputs, &indices);
    bad.swap(0, 1);
    let err = session
        .stage_reload(&published, &bad, |_| true)
        .err()
        .unwrap();
    assert_eq!(err.phase, Phase::Masters);
    assert_eq!(err.detail, "requested order differs from master plan");
    same();
    let mut changed = order(inputs, &indices);
    changed.swap(1, 2);
    let err = session
        .stage_reload(&published, &changed, |phase| phase != Phase::Keys)
        .err()
        .unwrap();
    assert_eq!(err.phase, Phase::Keys);
    assert_eq!(err.detail, "cancelled at phase boundary");
    same();
    let pending = session
        .stage_reload(&published, &changed, |_| true)
        .unwrap();
    same();
    assert_eq!(pending.generation(), 3);
    pending.cancel();
    same();
    verify(&reader.current().unwrap(), installed);
    let ready = session
        .stage_reload(&published, &changed, |_| true)
        .unwrap();
    same();
    let next = ready.commit().unwrap();
    check_order(&reader.current().unwrap(), &changed, 3);
    verify(&next, installed);
    verify(&published, installed);
    assert!(next.registry().form(published.forms()[0].handle).is_err());
    println!(
        "plugins={} generations=1,2,3 missing=refused order=refused cancel=retained forms={}",
        inputs.len(),
        next.forms().len()
    );
}

fn sub(tag: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    [tag.as_slice(), &(bytes.len() as u16).to_le_bytes(), bytes].concat()
}
fn record(tag: &[u8; 4], flags: u32, id: u32, body: &[u8]) -> Vec<u8> {
    [
        tag.as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &flags.to_le_bytes(),
        &id.to_le_bytes(),
        &[0; 4],
        &131u16.to_le_bytes(),
        &[0; 2],
        body,
    ]
    .concat()
}
fn mock(i: usize) -> Input {
    let masters = match i {
        0 => 0,
        3 => 3,
        _ => 1,
    };
    let mut header = sub(b"HEDR", b"\0\0\x80\x3f\x02\0\0\0\x01\x09\0\0");
    for name in &MOCK[..masters] {
        header.extend(sub(b"MAST", format!("{name}\0").as_bytes()));
        header.extend(sub(b"DATA", &[0; 8]));
    }
    let (tag, id, body) = if i == 3 {
        (
            b"FLST",
            0x03000900,
            [0x800u32, 0x01000800, 0x02000800]
                .into_iter()
                .flat_map(|v| sub(b"LNAM", &v.to_le_bytes()))
                .collect::<Vec<_>>(),
        )
    } else {
        (b"KYWD", ((masters as u32) << 24) | 0x800, vec![])
    };
    let child = record(tag, 0, id, &body);
    let bytes = [
        record(b"TES4", 1, 0, &header),
        b"GRUP".to_vec(),
        ((24 + child.len()) as u32).to_le_bytes().to_vec(),
        tag.to_vec(),
        vec![0; 12],
        child,
    ]
    .concat();
    Input {
        name: MOCK[i],
        source: MemorySource::from_vec(bytes, SourceGeneration::new(1)),
    }
}

#[test]
fn synthetic_ordered_and_dependent_selections() {
    let inputs = [0, 1, 2, 3].map(mock);
    let before = inputs.each_ref().map(|p| p.source.as_slice().to_vec());
    for n in [3, 4] {
        exercise(&inputs[..n], LoadProfile::StrictDefault);
    }
    for (p, bytes) in inputs.iter().zip(before) {
        assert_eq!(p.source.as_slice(), bytes);
    }
}

struct Workspace(PathBuf);
impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
impl Workspace {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nck-c08-{label}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, script: &str, profile: LoadProfile, success: bool) -> String {
        fs::write(self.0.join("commands.txt"), script).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
            .current_dir(&self.0)
            .args([
                "--profile",
                profile.as_str(),
                "--document-script",
                "commands.txt",
            ])
            .output()
            .unwrap();
        let out = String::from_utf8(output.stdout).unwrap();
        let err = String::from_utf8(output.stderr).unwrap();
        assert_eq!(
            output.status.code(),
            Some(if success { 0 } else { 1 }),
            "{out}\n{err}"
        );
        if success {
            assert!(err.is_empty(), "{err}");
            assert!(out.contains("status=complete coverage=partial"), "{out}");
            out
        } else {
            err
        }
    }
}

fn probe(bits: u32) -> Vec<u8> {
    let mut bytes = record(
        b"TES4",
        0,
        0,
        &sub(b"HEDR", b"\0\0\x80\x3f\x02\0\0\0\x01\x08\0\0"),
    );
    let body = [
        sub(b"EDID", b"C08_Probe\0"),
        sub(b"FLTV", &bits.to_le_bytes()),
    ]
    .concat();
    bytes.extend(b"GRUP\x4a\0\0\0GLOB");
    bytes.extend([0; 12]);
    bytes.extend(record(b"GLOB", 0, 0x800, &body));
    assert_eq!(bytes.len(), 116);
    bytes
}

fn edit(w: &Workspace, file: bool) {
    let strict = LoadProfile::StrictDefault;
    let before = probe(0xbf800000);
    let seed = w.0.join("Probe.esp");
    let start = if file {
        fs::write(&seed, &before).unwrap();
        "open active=Probe.esp Probe.esp"
    } else {
        "new-esp Probe.esp C08_Probe BF800000"
    };
    let err = w.run(
        &format!("{start}\nset-glob-fltv 1:1 Probe.esp:800 422A0000\nsave_as 1:1 . rejected"),
        strict,
        false,
    );
    assert!(err.contains("StaleRevision"), "{err}");
    assert!(!w.0.join("rejected").exists());
    let commands = [
        start,
        "validate-glob 1:0 Probe.esp:800 C08_Probe BF800000",
        "set-glob-fltv 1:0 Probe.esp:800 422A0000",
        "glob-fltv 1:1 Probe.esp:800",
        "save_as 1:1 . final",
    ]
    .join("\n");
    let out = w.run(&commands, strict, true);
    assert!(
        out.contains("original_bits=BF800000 effective_bits=422A0000 pending=true dirty=true"),
        "{out}"
    );
    let saved = w.0.join("final/Probe.esp");
    let after = probe(0x422a0000);
    assert_eq!(fs::read(&saved).unwrap(), after);
    if file {
        let reopen = [
            "open active=Probe.esp final/Probe.esp",
            "validate-glob 1:0 Probe.esp:800 C08_Probe 422A0000",
            "inspect-typed 1:0 Probe.esp:800",
            "status",
        ]
        .join("\n");
        let fresh = w.run(&reopen, strict, true);
        for part in [
            "winner_plugin=probe.esp winner_localized=false raw_id=00000800",
            "raw_bits=422A0000 f32_view=42.5",
            "dirty=false changes=0 undo_depth=0",
        ] {
            assert!(fresh.contains(part), "{fresh}");
        }
        assert_eq!(fs::read(seed).unwrap(), before);
        assert_eq!(fs::read(saved).unwrap(), after);
    }
}

#[test]
fn independent_memory_edit_and_byte_oracle() {
    edit(&Workspace::new("memory"), false);
}

fn installed(with_mod: bool) {
    assert!(cfg!(windows), "Windows verified copies required");
    assert_eq!(
        std::env::var("NCK_C08_VERIFIED").as_deref(),
        Ok(if with_mod { "authorized-mod" } else { "dlc" })
    );
    let data = PathBuf::from(std::env::var_os("CK_CLI_DATA").expect("verified ESM cache required"));
    let mut paths = vec![];
    let mut inputs = vec![];
    let mut remaining = 512 * MIB;
    for &(name, len) in &INSTALLED[..if with_mod { 4 } else { 3 }] {
        let path = if name == "SimSettlements.esm" {
            PathBuf::from(
                std::env::var_os("CK_CLI_SIM_COPY")
                    .expect("authorized SimSettlements copy required"),
            )
        } else {
            data.join(name)
        };
        assert!(path.is_absolute());
        assert_eq!(path.file_name().unwrap(), name);
        assert_eq!(fs::metadata(&path).unwrap().len(), len, "{name}");
        let generation = SourceGeneration::new(inputs.len() as u64 + 1);
        let file = FileSource::open_autonomous(&path, generation).unwrap();
        let source = snapshot_coherent_within_budget(&file, remaining, generation, None).unwrap();
        assert_eq!(source.as_slice().len() as u64, len);
        remaining = remaining.checked_sub(len).unwrap();
        inputs.push(Input { name, source });
        paths.push(format!("\"{}\"", path.to_str().unwrap()));
    }
    let profile = LoadProfile::FullCompatibleCk111246;
    exercise(&inputs, profile);
    drop(inputs);
    let w = Workspace::new(if with_mod { "authorized" } else { "official" });
    edit(&w, true);
    paths.swap(1, 2);
    let open = format!("open {} final/Probe.esp", paths.join(" "));
    let mut script = [
        open.as_str(),
        "catalog limit=1",
        "select fallout4.esm:876",
        "inspect",
        "select probe.esp:800",
        "inspect-typed 1:0 probe.esp:800",
        "status",
    ]
    .join("\n");
    if with_mod {
        script.push_str("\nselect simsettlements.esm:6349\ninspect");
    }
    let out = w.run(&script, profile, true);
    let mut names = vec!["fallout4.esm", "dlcnukaworld.esm", "dlccoast.esm"];
    if with_mod {
        names.push("simsettlements.esm");
    }
    names.push("probe.esp");
    assert!(
        out.contains(&format!("active=None plugins={names:?}")),
        "{out}"
    );
    for part in [
        "cmd=catalog status=ok",
        "form=fallout4.esm:000876 class=regular",
        "cmd=inspect_slots total=9 offset=0 returned=9",
        "index=0 raw=0100080D original_raw=0100080D modified=false target=fallout4.esm:00080D type=GLOB origin=physical",
        "winner_plugin=probe.esp winner_localized=false raw_id=00000800",
        "raw_bits=422A0000 f32_view=42.5",
        "dirty=false changes=0 undo_depth=0",
    ] {
        assert!(out.contains(part),"{part}: {out}");
    }
    if with_mod {
        assert!(
            out.contains("form=simsettlements.esm:006349 class=regular")
                && out.contains("cmd=inspect_slots total=523"),
            "{out}"
        );
    }
    assert_eq!(
        fs::read(w.0.join("final/Probe.esp")).unwrap(),
        probe(0x422a0000)
    );
}

#[test]
#[ignore = "mandatory Windows Release with verified base and DLC cache"]
fn installed_official() {
    installed(false)
}

#[test]
#[ignore = "mandatory separate Windows Release with authorized mod copy"]
fn installed_authorized_mod() {
    installed(true)
}
