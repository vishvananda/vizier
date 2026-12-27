//! One draw replacement among many permanents that replace nothing.
use super::super::{DrawReplacementPlan, plan_draw_replacements};
use crate::game::command::{BoundaryPlan, InitialMutation};
use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_batch_to_zone, object_in,
};
use crate::state::{DamageState, DrawInstruction, ObjectRole, PermanentState, Timestamp, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const DOUBLER: &str = "00000000-0000-4000-8000-000000006401";
const BYSTANDER: &str = "00000000-0000-4000-8000-000000006402";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006401","name":"Generic Draw Doubler","layout":"normal","type_line":"Enchantment","oracle_text":"If you would draw a card, draw two cards instead.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006402","name":"Generic Bystander","layout":"normal","type_line":"Creature","power":"3","toughness":"3","oracle_text":"","keywords":[]}"#,
);

/// Rules 614.5 and 614.11: the one rule applies once to the draw, beside
/// 1,000 permanents that state no replacement.
#[test]
fn one_doubler_among_a_thousand_others_draws_two_cards() {
    let mut deck = vec![BYSTANDER; 1_004];
    deck.push(DOUBLER);
    let mut engine =
        engine_with_card_source_and_opening(MatchId([65; 16]), CARDS, &deck, &[BYSTANDER; 8], 0);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = PlayerId(1);
    let library = engine.location(ZoneKind::Library, Some(player));
    let doubler = object_in(&engine, Some(player), ZoneKind::Library, DOUBLER);
    let mut cards: Vec<ObjectId> = engine
        .objects_in(library)
        .iter()
        .copied()
        .filter(|card| *card != doubler)
        .take(1_000)
        .collect();
    cards.push(doubler);
    let timestamp = engine.state.next_timestamp;
    move_batch_to_zone(
        &mut engine,
        &cards,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        // No command of the driver takes this number.
        1_000_000,
    );
    let plan = BoundaryPlan {
        draws: vec![DrawInstruction {
            player,
            count: 1,
            observation: None,
        }],
        ..BoundaryPlan::default()
    };
    let Ok(DrawReplacementPlan::Complete(plan)) = plan_draw_replacements(&engine, plan, &mut 0)
    else {
        panic!("one mandatory rule asks nothing");
    };
    assert!(plan.draws.is_empty());
    assert_eq!(plan.ordered_draws.len(), 2);
    assert!(plan.ordered_draws.iter().all(|mutation| matches!(
        mutation,
        InitialMutation::Draw(draw) if draw.player == player && draw.count == 1
    )));
}
