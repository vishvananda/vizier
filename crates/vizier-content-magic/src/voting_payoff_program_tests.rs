use super::*;

pub(crate) fn canonical_payoffs_cover_filtered_and_unfiltered_subjects_and_both_tails() {
    for kind in [
        PayoffKind::OpponentResources,
        PayoffKind::VoterTurnsControl {
            exile_source: false,
        },
        PayoffKind::VoterTurnsControl { exile_source: true },
    ] {
        for card_types in [0, 1, 2, 4, 3] {
            let spec = PayoffProgram {
                domain: vizier_rules::VoteDomain::Named(vec!["alpha".into(), "beta".into()]),
                card_types,
                kind,
            };
            assert_eq!(decode(&build(&spec)), Some(spec));
        }
    }
}
pub(crate) fn historical_outputs_cannot_feed_an_unproved_suffix() {
    let spec = PayoffProgram {
        domain: vizier_rules::VoteDomain::Named(vec!["alpha".into(), "beta".into()]),
        card_types: 1,
        kind: PayoffKind::OpponentResources,
    };
    let program = build(&spec);
    let mut changed = program.clone();
    changed.operations.insert(
        changed.operations.len() - 1,
        Operation::LoadCapture {
            out: Register::new(20, ValueType::ObjectSet),
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
    );
    assert!(
        decode(&changed).is_none(),
        "a historical selection becomes live"
    );
    let mut changed = program.clone();
    changed.captures[0].kind = CaptureKind::LockedTarget;
    assert!(decode(&changed).is_none(), "capture provenance changes");
    let mut changed = program.clone();
    changed.parameters[0] = Register::new(1, ValueType::Object);
    assert!(decode(&changed).is_none(), "source alias changes");
    let mut changed = program;
    let Operation::ForEach { operations, .. } = &mut changed.operations[6] else {
        panic!("payoff loop")
    };
    operations.push(Operation::Return);
    assert!(
        decode(&changed).is_none(),
        "completed iterations may not change the suffix"
    );
}
