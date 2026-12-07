use super::*;
use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
use crate::state::MagicEventKind;
use vizier_core::{MatchId, PlayerId};
use vizier_rules::{CapturedRuleKind, DurationKind};

pub(in crate::game) fn captured_requirement_locks_both_incarnations_counts_instances_and_expires() {
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"provoke-contract"),
        CARDS,
        &[BEARS, BEARS],
        &[BEARS, BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    for expected in 1..=2 {
        let id = engine.state.effects().next_ids(1).unwrap()[0];
        let event = create(
            &engine,
            QueryEffectRequest {
                id,
                source: &ObjectReference::Live(attackers[0]),
                controller: PlayerId(1),
                program: crate::game::query::CORE_SPELL_PROGRAM,
                subject: Subject::Object(ObjectReference::Live(blockers[0])),
                duration: DurationKind::UntilEndOfCombat,
                rule: CapturedRuleKind::BlockSourceIfAble,
            },
        )
        .unwrap()
        .unwrap();
        let MagicEventKind::EffectCreated(effect) = event else {
            panic!("query effect")
        };
        assert_eq!(
            crate::game::effect_capture_layout::query_layouts(match &effect.kind {
                EffectKind::Query(query) => query,
                _ => panic!("query"),
            }),
            Some(
                &[crate::state::CaptureLayout::Fixed(&[
                    crate::state::CaptureSlot::Object
                ])][..]
            )
        );
        engine.state.effects_mut().insert_with(|_| effect).unwrap();
        crate::game::test_support::assert_recipient_roots(&engine);
        assert_eq!(
            requirement_count(&engine, blockers[0], attackers[0]),
            expected
        );
        assert_eq!(
            crate::game::forced_blocking::requirement_count(&engine, blockers[0], &[attackers[0]]),
            expected
        );
        assert_eq!(requirement_count(&engine, blockers[1], attackers[0]), 0);
        assert_eq!(requirement_count(&engine, blockers[0], attackers[1]), 0);
    }
    driver.finish_turn(&mut engine);
    assert_eq!(requirement_count(&engine, blockers[0], attackers[0]), 0);
}
