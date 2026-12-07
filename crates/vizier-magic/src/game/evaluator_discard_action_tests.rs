use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};

#[test]
fn singular_discard_hand_preserves_the_explicit_player() {
    crate::game::hand_discard_player_view_tests::revealed_discard_views_roundtrip_and_bind_the_issued_choice();
    crate::game::hand_discard_filter_tests::reveal_includes_excluded_lands_and_restores_the_filtered_choice();
    crate::game::hand_discard_filter_tests::surveil_tail_uses_the_committed_discard_and_restores_its_root();
    crate::game::hand_discard_filter_tests::amass_tail_creates_an_army_after_the_discard();
    crate::game::resolution_evaluation::optional_private_nonland_hand_discard_is_admitted_only_for_its_aura_trigger();
    crate::game::resolution_evaluation::revealed_discard_admission_refuses_an_unowned_tail_or_count(
    );
    crate::game::madness::tests::only_discarded_madness_cards_replace_graveyard_with_exile();
    crate::game::recruit_tests::recruit_draw_discard_reward_and_recipient_continuation();
    let player = Register::new(0, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::DiscardHand)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DiscardHand,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::DiscardHand));
    let ruleset = builder.freeze().expect("singular discard-hand ruleset");
    let player = PlayerId(3);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(player)],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::DiscardHands {
                restock_bonus: None,
                players: vec![player],
            }
        )])
    );
}

#[test]
fn staged_discard_carries_controller_and_bounded_bonus() {
    let program = vizier_rules::hand_discard_restock_program(ProgramKind::Resolution, 1)
        .expect("bounded program");
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::DiscardHand));
    builder.provide_capability(Capability::DrawProposal);
    let ruleset = builder.freeze().expect("restock ruleset");
    let player = PlayerId(3);
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(player)]
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::DiscardHands {
                players: vec![player],
                restock_bonus: Some(1),
            }
        )])
    );
}
