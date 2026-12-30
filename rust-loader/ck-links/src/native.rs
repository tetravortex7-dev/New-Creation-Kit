use super::*;
use ck_keys::{FormNamespaceClass, KeyProfile, LocalFormNumber};

const BASE_HASH: [u8; 32] = [
    0xA3, 0xFA, 0x1E, 0x66, 0xD7, 0x5F, 0x80, 0xF3, 0x3F, 0x86, 0x4B, 0xF4, 0x71, 0xD2, 0x5B, 0x27,
    0xF4, 0x8C, 0x1C, 0xDB, 0xB9, 0x7A, 0xCB, 0x55, 0xC4, 0xDF, 0x83, 0xB6, 0x4C, 0xCE, 0xE1, 0xD9,
];
const HC: [(u32, u32); 9] = [
    (0x0100080D, 0x0000080D),
    (0x01000810, 0x00000810),
    (0x01000812, 0x00000812),
    (0x01000846, 0x00000846),
    (0x01000848, 0x00000848),
    (0x0100084C, 0x0000084C),
    (0x01000854, 0x00000854),
    (0x0100088A, 0x0000088A),
    (0x010008B1, 0x000008B1),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Builtin(u8);

impl Builtin {
    pub(crate) fn from_key(key: &StableFormKey) -> Option<Self> {
        (key.namespace().canonical_name() == "fallout4.esm")
            .then(|| Self::find(key.local().raw()))
            .flatten()
    }
    fn find(id: u32) -> Option<Self> {
        super::avif_246::AVIF
            .binary_search_by_key(&id, |r| r.0)
            .ok()
            .map(|i| Self(i as u8))
    }
    pub fn kind(self) -> FourCc {
        FourCc(*b"AVIF")
    }
    pub fn numeric_id(self) -> u32 {
        super::avif_246::AVIF[self.0 as usize].0
    }
    pub fn editor_id(self) -> &'static str {
        super::avif_246::AVIF[self.0 as usize].1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Physical(VersionHandle),
    Builtin(Builtin),
}
impl Target {
    pub fn physical(self) -> Option<VersionHandle> {
        match self {
            Self::Physical(v) => Some(v),
            Self::Builtin(_) => None,
        }
    }
}
impl From<VersionHandle> for Target {
    fn from(v: VersionHandle) -> Self {
        Self::Physical(v)
    }
}
impl PartialEq<VersionHandle> for Target {
    fn eq(&self, v: &VersionHandle) -> bool {
        self.physical() == Some(*v)
    }
}

impl Resolution {
    pub fn target(self) -> Option<Target> {
        match self {
            Self::Winner(WinnerOutcome::ActiveWinner { version, .. }) => {
                Some(Target::Physical(version))
            }
            Self::Builtin(b) => Some(Target::Builtin(b)),
            _ => None,
        }
    }
}

pub struct BaseFingerprint<'a> {
    source: &'a ck_io::MemorySource,
    digest: Option<[u8; 32]>,
}

const BASE_BYTES: usize = 330776576;

impl<'a> BaseFingerprint<'a> {
    pub fn during<T>(
        source: Option<&'a ck_io::MemorySource>,
        prepare: impl FnOnce() -> T,
    ) -> (T, Option<Self>) {
        let Some(source) = source.filter(|s| s.as_slice().len() == BASE_BYTES) else {
            return (prepare(), None);
        };
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .stack_size(128 << 10)
                .spawn_scoped(scope, move || Self::compute(source))
                .ok();
            let prepared = prepare();
            (prepared, worker.and_then(|w| w.join().ok()))
        })
    }

    fn compute(source: &'a ck_io::MemorySource) -> Self {
        Self {
            source,
            digest: ck_io::sha256(source.as_slice()),
        }
    }

    fn matches_expected(source: &ck_io::MemorySource, proof: Option<Self>) -> bool {
        source.as_slice().len() == BASE_BYTES && Self::digest_for(source, proof) == Some(BASE_HASH)
    }

    fn digest_for(source: &ck_io::MemorySource, proof: Option<Self>) -> Option<[u8; 32]> {
        if let Some(p) = proof.filter(|p| std::ptr::eq(p.source, source)) {
            p.digest
        } else {
            ck_io::sha256(source.as_slice())
        }
    }
}

pub(super) struct Profile {
    pub(super) owner: VersionHandle,
    pub(super) globals: HashMap<u32, FormHandle>,
}
impl Profile {
    pub(super) fn verify(
        registry: &FormRegistry,
        policy: &WinnerPolicy,
        source: &dyn ck_io::ByteSource,
        fingerprint: Option<BaseFingerprint<'_>>,
    ) -> Result<Self, LinkError> {
        let bad = LinkError::IncompatibleNative;
        let base = registry
            .plugins()
            .iter()
            .find(|p| p.key.canonical_name() == "fallout4.esm")
            .ok_or(bad("missing base"))?;
        let source = ck_io::concrete_memory_source(source)
            .ok_or(bad("concrete immutable snapshot required"))?;
        if ck_io::ByteSource::identity(source) != &base.source_identity
            || registry.concrete_base_source() != Some(&base.source_identity)
            || !BaseFingerprint::matches_expected(source, fingerprint)
        {
            return Err(bad("base fingerprint mismatch"));
        }
        let key = |id| {
            StableFormKey::new(
                base.key.clone(),
                LocalFormNumber::new(
                    id,
                    FormNamespaceClass::Regular,
                    &KeyProfile::fallout4_candidate_conservative(),
                )
                .unwrap(),
            )
        };
        let checked = |id, kind| -> Result<_, LinkError> {
            let form = registry
                .form_by_stable_key(&key(id))
                .ok_or(bad("missing physical form"))?;
            let mut physical = false;
            for &version in &form.versions {
                let r = registry.version(version)?;
                check_layer(
                    kind,
                    r.record_type(),
                    r.plugin_idx == base.idx,
                    &mut physical,
                )?;
            }
            if !physical {
                return Err(bad("missing base definition"));
            }
            Ok(form.handle)
        };
        for &(id, _) in &super::avif_246::AVIF {
            if registry.form_by_stable_key(&key(id)).is_some() {
                checked(id, FourCc(*b"AVIF"))?;
            }
        }
        let owner = checked(0x876, FourCc(*b"FLST"))?;
        let actual = registry
            .form(owner)?
            .versions
            .iter()
            .copied()
            .find(|h| registry.version(*h).is_ok_and(|v| v.plugin_idx == base.idx))
            .ok_or(bad("missing HC_Rules"))?;
        let record = registry.version(actual)?;
        let fields = record
            .retained_fields()
            .ok_or(bad("missing HC_Rules fields"))?;
        let header = fields
            .form_id
            .as_form()
            .ok_or(bad("missing HC_Rules header"))?;
        if record.raw_header.internal_version != 131
            || !header.raw.mast_version().masters().is_empty()
            || record.raw_form_id() != 0x876
        {
            return Err(bad("HC_Rules header mismatch"));
        }
        let refs = fields
            .form_references()
            .filter(|(p, _)| p.leaf().tag.0 == *b"LNAM")
            .map(|(p, f)| (p.depth(), p.leaf().occurrence as usize, f.raw_u32()));
        if !hc_signature(refs) {
            return Err(bad("HC_Rules signature mismatch"));
        }
        let mut globals = HashMap::new();
        for (raw, id) in HC {
            let form = checked(id, FourCc(*b"GLOB"))?;
            let winner = registry
                .resolve_winner(form, policy)?
                .active_version()
                .ok_or(bad("inactive HC_Rules target"))?;
            if registry.version(winner)?.plugin_idx != base.idx {
                return Err(bad("unverified HC_Rules override"));
            }
            globals.insert(raw, form);
        }
        Ok(Self {
            owner: actual,
            globals,
        })
    }
}

fn check_layer(
    wanted: FourCc,
    actual: FourCc,
    base: bool,
    seen: &mut bool,
) -> Result<(), LinkError> {
    if actual != wanted {
        return Err(LinkError::IncompatibleNative("physical type collision"));
    }
    if base && *seen {
        return Err(LinkError::IncompatibleNative("duplicate base identity"));
    }
    *seen |= base;
    Ok(())
}

fn hc_signature(iter: impl Iterator<Item = (usize, usize, u32)>) -> bool {
    iter.eq(HC.iter().enumerate().map(|(i, (raw, _))| (1, i, *raw)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(any(windows, all(target_os = "linux", target_env = "gnu")))]
    #[test]
    fn fingerprint_is_bound_to_exact_snapshot_not_name_size_or_generation() {
        use ck_io::{MemorySource, SourceGeneration};
        let make = |bytes, gen| MemorySource::from_vec(bytes, SourceGeneration::new(gen));
        let a = make(vec![0, 1, 2], 1);
        let same_generation = make(vec![0, 9, 2], 1);
        let replacement = make(vec![0, 9, 2], 2);
        let digest_a = ck_io::sha256(a.as_slice()).unwrap();
        let digest_b = ck_io::sha256(same_generation.as_slice()).unwrap();
        assert_ne!(digest_a, digest_b);
        assert_eq!(
            BaseFingerprint::digest_for(&a, Some(BaseFingerprint::compute(&a))),
            Some(digest_a)
        );
        for other in [&same_generation, &replacement] {
            assert_eq!(
                BaseFingerprint::digest_for(other, Some(BaseFingerprint::compute(&a))),
                Some(digest_b)
            );
        }
        let failed = BaseFingerprint {
            source: &a,
            digest: None,
        };
        assert_eq!(BaseFingerprint::digest_for(&a, Some(failed)), None);
        assert_eq!(BaseFingerprint::digest_for(&a, None), Some(digest_a));
    }

    #[cfg(any(windows, all(target_os = "linux", target_env = "gnu")))]
    #[test]
    fn exact_size_wrong_bytes_and_missing_provider_do_not_match_profile() {
        use ck_io::{MemorySource, SourceGeneration};
        let source = MemorySource::from_vec(vec![0; BASE_BYTES], SourceGeneration::new(1));
        let computed = BaseFingerprint::compute(&source);
        assert!(computed.digest.is_some());
        assert!(!BaseFingerprint::matches_expected(&source, Some(computed)));
        let no_digest = BaseFingerprint {
            source: &source,
            digest: None,
        };
        assert!(!BaseFingerprint::matches_expected(&source, Some(no_digest)));
        let short = MemorySource::from_vec(vec![0], SourceGeneration::new(1));
        let wrong_size = BaseFingerprint {
            source: &short,
            digest: Some(BASE_HASH),
        };
        assert!(!BaseFingerprint::matches_expected(&short, Some(wrong_size)));
    }

    #[test]
    fn rejects_conflicting_type_and_duplicate_base_binding() {
        let av = FourCc(*b"AVIF");
        let mut seen = false;
        assert!(check_layer(av, FourCc(*b"GLOB"), true, &mut seen).is_err());
        assert!(!seen);
        assert!(check_layer(av, av, true, &mut seen).is_ok());
        assert!(seen);
        assert!(check_layer(av, av, false, &mut seen).is_ok());
        assert!(check_layer(av, av, true, &mut seen).is_err());
    }
    #[test]
    fn inventory_matches_every_preload_observation_without_duplicates() {
        let mut expected: Vec<_> = include_str!("../../ck-cli/tests/ck-1.11.246.tsv")
            .lines()
            .skip(1)
            .filter_map(|line| {
                let mut c = line.split('\t');
                let kind = c.nth(2)?;
                let id = u32::from_str_radix(c.next()?, 16).unwrap();
                let edid = c.next()?;
                let before = c.next()?;
                if before == "-" {
                    return None;
                }
                assert_eq!(kind, "AVIF");
                assert_eq!(edid, before);
                Some((id, before))
            })
            .collect();
        expected.sort_unstable();
        assert_eq!(expected.as_slice(), super::super::avif_246::AVIF);
        for (id, name) in expected {
            let b = Builtin::find(id).unwrap();
            assert_eq!(
                (b.numeric_id(), b.editor_id(), b.kind()),
                (id, name, FourCc(*b"AVIF"))
            );
        }
        assert!(Builtin::find(0).is_none());
        assert!(Builtin::find(0x1000310).is_none());
    }
    #[test]
    fn signature_requires_all_positions_exact_order_and_field_depth() {
        let mut slots: Vec<_> = HC
            .iter()
            .enumerate()
            .map(|(i, (v, _))| (1, i, *v))
            .collect();
        assert!(hc_signature(slots.iter().copied()));
        assert!(!hc_signature(slots[..8].iter().copied()));
        slots.swap(2, 3);
        assert!(!hc_signature(slots.iter().copied()));
        slots.swap(2, 3);
        slots[0].2 = 0x080d;
        assert!(!hc_signature(slots.iter().copied()));
        slots[0] = (2, 0, HC[0].0);
        assert!(!hc_signature(slots.iter().copied()));
    }
}
