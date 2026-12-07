use crate::{
    evidence::RecordError,
    syntax::SyntaxIdentity,
    syntax_evidence::{Descriptor, Error, Receipt, Span, SyntaxEvidence},
};
use vizier_core::{CanonicalHasher, Hash256};
fn form(id: &str) -> Descriptor {
    Descriptor {
        id: id.into(),
        mechanic: "fixture.mechanic".into(),
        fixtures: vec!["fixture.json".into()],
    }
}
fn receipt() -> Receipt {
    Receipt {
        syntax: "fixture.form".into(),
        carrier_hash: Hash256([1; 32]),
        location: "effect.0.target".into(),
        span: Some(Span {
            start: 2,
            end: 4,
            text: "λ".into(),
        }),
    }
}
fn hash(e: &SyntaxEvidence<u32>) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"syntax-evidence-test");
    e.hash_into(&mut hash, |h, k| h.u32(*k));
    hash.finish()
}
#[test]
fn syntax_evidence_checks_inventory_and_receipts_without_claiming_unused_support() {
    let expected = SyntaxEvidence::new(
        [form("fixture.form"), form("unused.form")],
        [(0, receipt())],
    )
    .unwrap();
    let reordered = SyntaxEvidence::new(
        [form("unused.form"), form("fixture.form")],
        [(0, receipt())],
    )
    .unwrap();
    assert_eq!(expected, reordered);
    assert_eq!(hash(&expected), hash(&reordered));
    assert_eq!(
        expected.used_forms().into_iter().collect::<Vec<_>>(),
        ["fixture.form"]
    );
    for mutation in 0..4 {
        let mut changed = receipt();
        match mutation {
            0 => changed.location = "effect.1.target".into(),
            1 => changed.carrier_hash = Hash256([2; 32]),
            2 => changed.span.as_mut().unwrap().text = "ab".into(),
            3 => changed.span = None,
            _ => unreachable!(),
        }
        let changed =
            SyntaxEvidence::new(expected.forms().values().cloned(), [(0, changed)]).unwrap();
        assert_eq!(
            changed.verify(&expected),
            Err(Error::Use(RecordError::Stale(0)))
        );
        assert_ne!(hash(&changed), hash(&expected));
    }
    let missing = SyntaxEvidence::new(expected.forms().values().cloned(), []).unwrap();
    assert_eq!(
        missing.verify(&expected),
        Err(Error::Use(RecordError::Missing(0)))
    );
    assert_eq!(
        expected.verify(&missing),
        Err(Error::Use(RecordError::Unexpected(0)))
    );
    let mut stale = form("fixture.form");
    stale.fixtures.push("other.json".into());
    let stale = SyntaxEvidence::new([stale, form("unused.form")], [(0, receipt())]).unwrap();
    assert_eq!(
        stale.verify(&expected),
        Err(Error::Descriptor(RecordError::Stale("fixture.form".into())))
    );
    assert_ne!(hash(&stale), hash(&expected));
    let identity = SyntaxIdentity {
        id: "fixture.form",
        mechanic: "fixture.mechanic",
        fixtures: &["fixture.json"],
    };
    assert_eq!(expected.check_identity(identity), Ok(()));
    assert!(matches!(
        stale.check_identity(identity),
        Err(Error::Descriptor(RecordError::Stale(_)))
    ));
    assert!(matches!(
        expected.check_identity(SyntaxIdentity {
            id: "unknown",
            ..identity
        }),
        Err(Error::UnknownForm(_))
    ));
}
#[test]
fn syntax_evidence_refuses_duplicate_unknown_and_malformed_records() {
    assert!(matches!(
        SyntaxEvidence::<u32>::new([form("fixture.form"), form("fixture.form")], []),
        Err(Error::Descriptor(RecordError::Duplicate(_)))
    ));
    assert_eq!(
        SyntaxEvidence::new([form("fixture.form")], [(0, receipt()), (0, receipt())]).unwrap_err(),
        Error::Use(RecordError::Duplicate(0))
    );
    assert_eq!(
        SyntaxEvidence::new([], [(0, receipt())]).unwrap_err(),
        Error::UnknownForm("fixture.form".into())
    );
    for span in [
        Span {
            start: 4,
            end: 2,
            text: "λ".into(),
        },
        Span {
            start: 2,
            end: 3,
            text: "λ".into(),
        },
        Span {
            start: 2,
            end: 2,
            text: String::new(),
        },
    ] {
        let mut invalid = receipt();
        invalid.span = Some(span);
        assert_eq!(
            SyntaxEvidence::new([form("fixture.form")], [(0, invalid)]).unwrap_err(),
            Error::InvalidReceipt(0)
        );
    }
    for mutation in 0..4 {
        let mut invalid = form("fixture.form");
        match mutation {
            0 => invalid.id.clear(),
            1 => invalid.mechanic.clear(),
            2 => invalid.fixtures.clear(),
            3 => invalid.fixtures.push("fixture.json".into()),
            _ => unreachable!(),
        }
        assert!(matches!(
            SyntaxEvidence::<u32>::new([invalid], []),
            Err(Error::InvalidDescriptor(_))
        ));
    }
}

#[test]
fn syntax_evidence_reuses_inventory_with_independent_checked_uses() {
    let original = SyntaxEvidence::new([form("fixture.form")], [(0, receipt())]).unwrap();
    let second = original.with_uses([(1, receipt())]).unwrap();
    let rebuilt = SyntaxEvidence::new([form("fixture.form")], [(1, receipt())]).unwrap();
    assert_eq!(second, rebuilt);
    assert_eq!(hash(&second), hash(&rebuilt));
    assert_eq!(original.uses().keys().copied().collect::<Vec<_>>(), [0]);
    assert_eq!(second.uses().keys().copied().collect::<Vec<_>>(), [1]);
    assert!(
        original
            .with_uses([(1, receipt()), (1, receipt())])
            .is_err()
    );
    let mut unknown = receipt();
    unknown.syntax = "unknown.form".into();
    assert!(original.with_uses([(2, unknown)]).is_err());
    original
        .verify(&SyntaxEvidence::new([form("fixture.form")], [(0, receipt())]).unwrap())
        .unwrap();
}

#[test]
fn unbound_uses_preserve_receipts_and_all_structural_refusals() {
    let inventory = SyntaxEvidence::<u32>::new([form("fixture.form")], []).unwrap();
    for mutation in 0..7 {
        let mut receipt = receipt();
        match mutation {
            0 => {}
            1 => receipt.syntax = "unknown".into(),
            2 => receipt.location.clear(),
            3 => receipt.span.as_mut().unwrap().end = 1,
            4 => receipt.span.as_mut().unwrap().end = 2,
            5 => receipt.span.as_mut().unwrap().text.clear(),
            6 => receipt.span = None,
            _ => unreachable!(),
        }
        for duplicate in [false, true] {
            let uses = vec![(0, receipt.clone()); if duplicate { 2 } else { 1 }];
            let expected = inventory.with_uses(uses.clone());
            let bodies = uses.into_iter().map(|(key, r)| {
                (
                    key,
                    crate::syntax_evidence::UnboundReceipt {
                        syntax: r.syntax,
                        location: r.location,
                        span: r.span,
                    },
                )
            });
            let actual = inventory
                .check_unbound_uses(bodies)
                .map(|checked| checked.bind(Hash256([1; 32])));
            assert_eq!(
                actual, expected,
                "mutation {mutation}, duplicate {duplicate}"
            );
            if let Ok(actual) = actual {
                assert_eq!(hash(&actual), hash(&expected.unwrap()));
            }
        }
    }
}
