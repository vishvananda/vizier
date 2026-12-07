use super::*;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::state::PendingTriggerOrigin;
use vizier_core::MatchId;

#[test]
fn repeated_static_grants_keep_separate_upkeep_triggers() {
    const GRANT: &str = "00000000-0000-4000-8000-000000000063";
    const ARTIFACT: &str = "00000000-0000-4000-8000-000000000064";
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000063","name":"Any Energy Flux","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"All artifacts have \"At the beginning of your upkeep, sacrifice this artifact unless you pay {2}.\""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000064","name":"Any Test Artifact","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
    );
    let (mut engine, _, mut driver, _, artifacts) = setup_battlefield(
        MatchId(*b"step-grant-pair-"),
        &cards,
        &[GRANT, GRANT],
        &[ARTIFACT],
    );
    driver.finish_turn(&mut engine);
    let pending = engine
        .pending_trigger_order_decision()
        .expect("two triggers");
    assert_eq!(pending.player, PlayerId(2));
    assert_eq!(pending.candidates.len(), 2);
    let triggers = &engine.active_flow().pending_triggers;
    assert_eq!(triggers.len(), 2);
    let origins = triggers
        .iter()
        .map(|trigger| match &trigger.origin {
            PendingTriggerOrigin::Card {
                ability, source, ..
            } => (*ability, source),
            other @ PendingTriggerOrigin::Inherent(_) => {
                panic!("expected granted card trigger, got {other:?}")
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(origins[0], origins[1]);
    assert_eq!(*origins[0].1, ObjectReference::Live(artifacts[0]));
    let command = pending.choose(pending.candidates.clone()).unwrap();
    driver.commit(&mut engine, PlayerId(2), command);
    assert_eq!(engine.stack_objects().len(), 2);
}
