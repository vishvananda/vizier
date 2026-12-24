use super::source_blocking_prohibition_matches;
use crate::state::{ObjectReference, RulesSource, TypedValue};
use vizier_core::ObjectId;

pub(in crate::game) fn source_specific_block_prohibition_matches_only_its_target_and_source() {
    let blocker = ObjectId::from_parts(1, 1);
    let attacker = ObjectId::from_parts(2, 1);
    let other = ObjectId::from_parts(3, 1);
    assert_eq!(vizier_rules::CapturedRuleKind::CantBlockSource.tag(), 14);
    assert_eq!(
        vizier_rules::CapturedRuleKind::from_tag(14),
        Some(vizier_rules::CapturedRuleKind::CantBlockSource)
    );
    assert_eq!(vizier_rules::CapturedRuleKind::from_tag(255), None);
    let source = RulesSource::Object(ObjectReference::Live(attacker));
    let captured = [TypedValue::Object(ObjectReference::Live(blocker))];

    assert!(source_blocking_prohibition_matches(
        &source, &captured, blocker, attacker
    ));
    assert!(!source_blocking_prohibition_matches(
        &source, &captured, other, attacker
    ));
    assert!(!source_blocking_prohibition_matches(
        &source, &captured, blocker, other
    ));
    for (new_blocker, new_attacker) in [
        (ObjectId::from_parts(1, 2), attacker),
        (blocker, ObjectId::from_parts(2, 2)),
    ] {
        assert!(!source_blocking_prohibition_matches(
            &source,
            &captured,
            new_blocker,
            new_attacker
        ));
    }
}

pub(in crate::game) fn source_blocking_rules_preserve_roots_and_expire() {
    use crate::game::rule_query_effect::{QueryEffectRequest, Subject, cant_block_source, create};
    use crate::game::test_support::{BEARS, CARDS, assert_recipient_roots, setup_battlefield};
    use crate::state::{EffectKind, MagicEventKind};
    use vizier_core::{MatchId, PlayerId};
    use vizier_rules::{CapturedRuleKind, DurationKind};

    super::attached_wire_tests::attached_abilities_roundtrip_issued_actions_and_roots();

    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"cant-block-src01"),
        CARDS,
        &[BEARS, BEARS],
        &[BEARS, BEARS],
    );
    assert_recipient_roots(&engine);
    driver.enter_attack_declaration(&mut engine);
    for _ in 0..2 {
        let id = engine.state.effects().next_ids(1).unwrap()[0];
        let event = create(
            &engine,
            QueryEffectRequest {
                id,
                source: &ObjectReference::Live(attackers[0]),
                controller: PlayerId(1),
                program: crate::game::query::CORE_SPELL_PROGRAM,
                subject: Subject::Object(ObjectReference::Live(blockers[0])),
                duration: DurationKind::UntilEndOfTurn,
                rule: CapturedRuleKind::CantBlockSource,
            },
        )
        .unwrap()
        .unwrap();
        let MagicEventKind::EffectCreated(effect) = event else {
            panic!("rule effect")
        };
        let EffectKind::Query(query) = &effect.kind else {
            panic!("query effect")
        };
        assert!(crate::game::effect_capture_layout::query_captures_match(
            query,
            &effect.captured
        ));
        assert!(!crate::game::effect_capture_layout::query_captures_match(
            query,
            &[] as &[TypedValue]
        ));
        engine.state.effects_mut().insert_with(|_| *effect).unwrap();
        assert_recipient_roots(&engine);
        assert!(cant_block_source(&engine, blockers[0], attackers[0]));
        assert!(!cant_block_source(&engine, blockers[1], attackers[0]));
        assert!(!cant_block_source(&engine, blockers[0], attackers[1]));
    }
    driver.finish_turn(&mut engine);
    assert!(!cant_block_source(&engine, blockers[0], attackers[0]));
    assert_recipient_roots(&engine);
}
