#![cfg(target_os = "linux")]

use ck_document::{
    CancelControl, Document, DocumentConfig, Error, OpenRequest, PluginInput, SaveAsRequest,
};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Fixture {
    root: PathBuf,
    input: PathBuf,
    bytes: Vec<u8>,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!("nck-source-{label}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let input = root.join("Test.esp");
        let bytes = [
            b"TES4".as_slice(),
            &18u32.to_le_bytes(),
            &[0; 16],
            b"HEDR",
            &12u16.to_le_bytes(),
            &0.95f32.to_le_bytes(),
            &0u32.to_le_bytes(),
            &0x800u32.to_le_bytes(),
        ]
        .concat();
        fs::write(&input, &bytes).unwrap();
        Self { root, input, bytes }
    }

    fn assert_unchanged(&self) {
        let entries: Vec<_> = fs::read_dir(&self.root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(entries, [self.input.clone()]);
        assert_eq!(fs::read(&self.input).unwrap(), self.bytes);
    }

    fn on_disk(&self) -> PluginInput {
        PluginInput::from_file(self.input.clone(), true).unwrap()
    }

    fn assert_cli_refusal(&self, args: &[&str]) {
        let output = Command::new(env!("CARGO_BIN_EXE_ck-cli"))
            .env("TMPDIR", &self.root)
            .current_dir(&self.root)
            .args(args)
            .arg(&self.input)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains(&format!(
                "phase=Input file={:?} reason={}",
                self.input,
                refusal(1)
            )),
            "{stderr}"
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        for unexpected in [
            "phase=Framing",
            "phase=Publish",
            "phase=Save",
            "status=complete",
        ] {
            assert!(!stdout.contains(unexpected), "{stdout}");
        }
        self.assert_unchanged();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn refusal(generation: u64) -> String {
    format!("snapshot ImmutabilityUnproven {{ reason: NonLocalOrUnknownStorage {{ locality: Unknown }}, generation: SourceGeneration({generation}) }}")
}

fn assert_source_refusal(error: Error, generation: u64) {
    match error {
        Error::SourceLoad { plugin, detail } => {
            assert_eq!(plugin, "Test.esp");
            assert_eq!(detail, refusal(generation));
        }
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn read_stops_before_framing_or_publication() {
    Fixture::new("read").assert_cli_refusal(&[]);
}

#[test]
fn save_copy_stops_at_source_without_creating_a_workspace() {
    Fixture::new("save").assert_cli_refusal(&["--save-copy"]);
}

#[test]
fn rejected_first_document_cannot_save_or_publish_a_view() {
    let fixture = Fixture::new("first-open");
    let mut doc = Document::new(DocumentConfig::default());
    let original = doc.status();
    let reader = doc.reader();
    assert_source_refusal(
        doc.open(
            OpenRequest::new(vec![fixture.on_disk()]),
            CancelControl::none(),
        )
        .unwrap_err(),
        1,
    );
    assert_eq!(doc.status(), original);
    assert!(reader.current().is_none());
    let destination = SaveAsRequest::new(fixture.root.clone(), "output");
    assert!(matches!(
        doc.save_as(&doc.revision(), &destination),
        Err(Error::NoDocument)
    ));
    fixture.assert_unchanged();
}

#[test]
fn rejected_mixed_candidate_preserves_previous_memory_view_and_revision() {
    let fixture = Fixture::new("replace");
    let memory = |name, active| PluginInput::from_memory(name, fixture.bytes.clone(), active);
    let mut doc = Document::new(DocumentConfig::default());
    let first = doc
        .open(
            OpenRequest::new(vec![memory("Old.esp", true)]),
            CancelControl::none(),
        )
        .unwrap();
    let before = doc.status();
    let reader = doc.reader();
    let old = reader.current().unwrap();
    let mixed = OpenRequest::new(vec![memory("Other.esm", false), fixture.on_disk()]);
    assert_source_refusal(doc.open(mixed, CancelControl::none()).unwrap_err(), 3);
    assert_eq!(doc.status(), before);
    doc.check_revision(&first.revision).unwrap();
    assert_eq!(reader.current().unwrap().generation(), old.generation());
    fixture.assert_unchanged();
}

#[cfg(target_env = "gnu")]
#[test]
fn matching_digest_and_descriptor_do_not_promote_an_unproven_snapshot() {
    use ck_io::{
        sha256, snapshot_source_within_budget, validate_for_publication, FileSource, SourceError,
        SourceGeneration, StorageLocality, UnprovenReason,
    };
    use std::os::unix::fs::MetadataExt;

    let fixture = Fixture::new("preview");
    let source = FileSource::open_autonomous(&fixture.input, SourceGeneration::new(4)).unwrap();
    let writable = fs::OpenOptions::new()
        .write(true)
        .open(&fixture.input)
        .unwrap();
    let metadata = writable.metadata().unwrap();
    let observed = source.file_identity().snapshot;
    assert_eq!(observed.identity.volume_serial, metadata.dev());
    assert_eq!(observed.identity.file_index_64, metadata.ino());
    assert_eq!(observed.storage_locality, StorageLocality::Unknown);
    let preview = snapshot_source_within_budget(
        &source,
        fixture.bytes.len() as u64,
        SourceGeneration::new(5),
        None,
    )
    .unwrap();
    let expected = sha256(&fixture.bytes).expect("this positive digest check needs OpenSSL 3");
    assert_eq!(sha256(preview.as_slice()), Some(expected));
    let reason = UnprovenReason::NonLocalOrUnknownStorage {
        locality: StorageLocality::Unknown,
    };
    assert_eq!(
        validate_for_publication(&source),
        Err(SourceError::ImmutabilityUnproven {
            reason,
            generation: SourceGeneration::new(4),
        })
    );
    assert_eq!(
        validate_for_publication(&preview),
        Err(SourceError::ImmutabilityUnproven {
            reason,
            generation: SourceGeneration::new(5),
        })
    );
    fixture.assert_unchanged();
}
