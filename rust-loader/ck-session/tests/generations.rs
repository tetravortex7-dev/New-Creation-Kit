mod support;

use ck_format::FourCc;
use ck_keys::SessionFormKey;
use ck_masters::SourceRevision;
use ck_session::{Phase, Plugin, Session};
use ck_store::FormRegistry;
use ck_usage::{Event, Identity, Source, Usage};
use ck_validate::UsageEvidence;
use support::{plugin, record, source};

fn form_key(registry: &FormRegistry) -> SessionFormKey {
    registry
        .form(registry.forms_in_canonical_key_order()[0])
        .unwrap()
        .session_key
}

#[test]
fn independent_sessions_do_not_reuse_session_form_keys() {
    let data = source(vec![(
        FourCc(*b"KYWD"),
        vec![record(*b"KYWD", 0x801, 0, &[])],
    )]);
    let mut left = Session::new(2, 1 << 20);
    let mut right = Session::new(2, 1 << 20);
    let a = left.load(&[plugin(&data)]).unwrap();
    let b = right
        .load(&[Plugin {
            name: b"Unrelated.esm",
            ..plugin(&data)
        }])
        .unwrap();
    assert_eq!(a.generation(), 1);
    assert_eq!(b.generation(), 1);
    let ak = form_key(a.registry());
    let bk = form_key(b.registry());
    assert!(ak.generation().raw() < bk.generation().raw());
    assert_eq!(
        a.registry().form_handle_by_session_key(ak).unwrap(),
        Some(a.forms()[0].handle)
    );
    assert_eq!(
        b.registry().form_handle_by_session_key(bk).unwrap(),
        Some(b.forms()[0].handle)
    );
    assert!(a.registry().form_handle_by_session_key(bk).is_err());
    assert!(b.registry().form_handle_by_session_key(ak).is_err());
}

#[test]
fn failed_and_cancelled_builds_never_reuse_observed_keys() {
    let data = source(vec![(
        FourCc(*b"KYWD"),
        vec![record(*b"KYWD", 0x801, 0, &[])],
    )]);
    let mut session = Session::new(2, 1 << 20);
    let old = session.load(&[plugin(&data)]).unwrap();
    let old_key = form_key(old.registry());
    let mut cancelled_key = None;
    let cancelled = session
        .load_with(
            &[plugin(&data)],
            None,
            Some(&mut |r, _| {
                cancelled_key = Some(form_key(r));
                Ok(())
            }),
            |p| p != Phase::Publish,
        )
        .err()
        .unwrap();
    assert_eq!(cancelled.phase, Phase::Publish);
    let cancelled_key = cancelled_key.unwrap();
    let mut failed_key = None;
    let failed = session
        .load_with(
            &[plugin(&data)],
            None,
            Some(&mut |r, _| {
                failed_key = Some(form_key(r));
                Err("ordinary collection failure".into())
            }),
            |_| true,
        )
        .err()
        .unwrap();
    assert_eq!(failed.phase, Phase::Usage);
    let failed_key = failed_key.unwrap();
    assert_eq!(session.reader().current().unwrap().generation(), 1);
    let new = session
        .load_with(
            &[plugin(&data)],
            None,
            Some(&mut |r, u| {
                let identity = Identity::from_form(r.forms_in_canonical_key_order()[0]).unwrap();
                assert_eq!(
                    identity.source(),
                    Source::Registry {
                        store: r.store_id().raw(),
                        session: r.session_generation().raw()
                    }
                );
                u.apply(identity, Event::ConstructEmpty)
                    .map_err(|e| format!("{e:?}"))
            }),
            |_| true,
        )
        .unwrap();
    assert_eq!(new.generation(), 2);
    assert_eq!(new.forms()[0].usage, UsageEvidence::KnownRows(0));
    assert_eq!(
        old.registry().form_handle_by_session_key(old_key).unwrap(),
        Some(old.forms()[0].handle)
    );
    let new_key = form_key(new.registry());
    assert_eq!(
        new.registry().form_handle_by_session_key(new_key).unwrap(),
        Some(new.forms()[0].handle)
    );
    for expired in [old_key, cancelled_key, failed_key] {
        assert!(new_key.generation().raw() > expired.generation().raw());
        assert!(new.registry().form_handle_by_session_key(expired).is_err());
    }
    assert!(failed_key.generation().raw() > cancelled_key.generation().raw());
    assert!(cancelled_key.generation().raw() > old_key.generation().raw());
}

#[test]
fn empty_registry_still_validates_usage_source() {
    let data = source(vec![]);
    let mut session = Session::new(2, 1 << 20);
    let first = session
        .load_with(
            &[plugin(&data)],
            None,
            Some(&mut |r, _| {
                assert!(r.forms_in_canonical_key_order().is_empty());
                Ok(())
            }),
            |_| true,
        )
        .unwrap();
    assert!(first.forms().is_empty());
    let error = session
        .load_with(
            &[Plugin {
                revision: Some(SourceRevision(7)),
                ..plugin(&data)
            }],
            None,
            Some(&mut |_, u| {
                *u = Usage::new(Source::Capture(10));
                Ok(())
            }),
            |_| true,
        )
        .err()
        .unwrap();
    assert_eq!(error.phase, Phase::Usage);
    assert_eq!(session.reader().current().unwrap().generation(), 1);
}
