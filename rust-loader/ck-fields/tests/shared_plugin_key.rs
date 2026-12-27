mod common;

use ck_fields::{
    materialize_record, run_prep_fields, FieldErrorKind, FieldStreamEvent, MaterializeBudget,
    OpaqueRetention, SchemaRegistry,
};
use ck_format::FILE_FLAG_ESM;
use ck_keys::{KeyProfile, SessionGeneration};
use ck_masters::{parse_plugin_key, NamePolicyVersion};
use ck_prep::Config;

#[test]
fn separately_parsed_equal_alias_retains_spelling_and_same_logical_budget() {
    let bytes = common::tes4_record(FILE_FLAG_ESM, common::default_hedr(0, 0x900), &[], &[]);
    let bundle = common::build_bundle(
        &[("Base.esm", 1, &bytes)],
        SessionGeneration::new(921),
        KeyProfile::fallout4_candidate_conservative(),
    );
    let binding = bundle
        .trusted
        .bind_source(&bundle.session, &bundle.keys[0], &bundle.sources[0])
        .unwrap();
    let schema = SchemaRegistry::fallout4_proven();
    run_prep_fields(Config::default(), &schema, &[binding], |event| {
        if let FieldStreamEvent::Record { mut facts, .. } = event {
            let mut normal = MaterializeBudget::new(1024);
            let original = materialize_record(&facts, OpaqueRetention::SpanOnly, &mut normal)?;
            let alias =
                parse_plugin_key(b"BASE.ESM", NamePolicyVersion::AsciiCaseInsensitiveV1).unwrap();
            assert_eq!(facts.plugin_key, alias);
            assert_ne!(facts.plugin_key.raw_name(), alias.raw_name());
            facts.plugin_key = alias;
            let mut exact =
                MaterializeBudget::with_limits(normal.used_bytes(), normal.used_structural_bytes());
            let alias_owned = materialize_record(&facts, OpaqueRetention::SpanOnly, &mut exact)?;
            assert_eq!(original.plugin_key, alias_owned.plugin_key);
            assert_eq!(original.plugin_key.raw_name(), "Base.esm");
            assert_eq!(alias_owned.plugin_key.raw_name(), "BASE.ESM");
            assert_eq!(
                exact.used_structural_bytes(),
                normal.used_structural_bytes()
            );
            assert!(
                exact.used_structural_bytes()
                    >= std::mem::size_of::<ck_fields::RecordFactsOwned>() as u64
                        + facts.plugin_key.logical_backing_bytes()
            );
            assert_eq!(exact.used_bytes(), normal.used_bytes());
            let mut short = MaterializeBudget::with_limits(
                normal.used_bytes(),
                normal.used_structural_bytes() - 1,
            );
            assert!(matches!(
                materialize_record(&facts, OpaqueRetention::SpanOnly, &mut short)
                    .unwrap_err()
                    .kind,
                FieldErrorKind::StructuralBudgetExceeded { .. }
            ));
            assert_eq!(short.used_structural_bytes(), 0);
            assert_eq!(short.used_bytes(), 0);
        }
        Ok(true)
    })
    .unwrap();
}
