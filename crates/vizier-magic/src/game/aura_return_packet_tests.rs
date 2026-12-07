//! Class counterexamples for attachment-derived characteristics and death replacement.
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};
const AURA: &str = "00000000-0000-4000-8000-00000000ad01";
const CREATURE: &str = "00000000-0000-4000-8000-00000000ad02";
const KILL: &str = "00000000-0000-4000-8000-00000000ad03";
fn source(oracle: &str) -> String {
    let aura = serde_json::json!({"oracle_id":AURA,"name":"Generic Scaling Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":oracle}).to_string();
    format!(
        "{aura}\n{}\n{}",
        serde_json::json!({"oracle_id":CREATURE,"name":"Generic Aura Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":KILL,"name":"Generic Destruction","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."})
    )
}
fn attach(oracle: &str) -> (crate::MagicEngine, Driver, vizier_core::ObjectId) {
    let deck = [AURA, CREATURE, KILL];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([213; 16]), &source(oracle), &deck, &deck, 3);
    let player = PlayerId(1);
    let creature = object_in(&engine, Some(player), ZoneKind::Hand, CREATURE);
    let role = super::actions::permanent(player, engine.state.next_timestamp, false);
    move_to_zone(&mut engine, creature, ZoneKind::Battlefield, None, role, 1);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let aura = object_in(&engine, Some(player), ZoneKind::Hand, AURA);
    let mut driver = Driver::new();
    driver.next_command = 10;
    assert_recipient_roots(&engine);
    driver.cast_target(&mut engine, player, aura, crate::Target::Object(creature));
    driver.resolve(&mut engine);
    (engine, driver, creature)
}
pub(crate) fn attachment_count_includes_itself_without_an_artifact_type_in_the_catalog() {
    let (engine, _, creature) = attach(
        "Enchant creature\nEnchanted creature gets +1/+1 for each Aura and Equipment attached to it.",
    );
    assert!(
        engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Artifact")
            .is_none()
    );
    let current = engine.current_characteristics(creature).unwrap();
    assert_eq!(current.power.unwrap().get(), 3);
    assert_eq!(current.toughness.unwrap().get(), 3);
    assert_recipient_roots(&engine);
}
pub(crate) fn enchanted_creature_replacement_returns_the_host_and_survives_checkpoint() {
    let (mut engine, mut driver, creature) = attach(
        "Enchant creature\nCreatures you control that are enchanted get +1/+1.\nIf a creature you control that's enchanted would die, return it to its owner's hand instead.",
    );
    assert_eq!(
        engine
            .current_characteristics(creature)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
    driver.checkpoint(&engine);
    let kill = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, KILL);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        kill,
        crate::Target::Object(creature),
    );
    driver.resolve(&mut engine);
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CREATURE);
    assert_ne!(returned, creature);
    assert!(engine.state.objects().get(creature).is_none());
    assert_recipient_roots(&engine);
}

pub(crate) fn returning_aura_uses_departed_controller_and_refuses_mandatory_cancellation() {
    let oracle = "Enchant creature\nWhen enchanted creature leaves the battlefield, that creature's controller returns this Aura from its owner's graveyard to the battlefield.";
    let deck = [AURA, CREATURE, KILL];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([214; 16]), &source(oracle), &deck, &deck, 3);
    for player in [PlayerId(1), PlayerId(2)] {
        let creature = object_in(&engine, Some(player), ZoneKind::Hand, CREATURE);
        let role = super::actions::permanent(player, engine.state.next_timestamp, false);
        move_to_zone(
            &mut engine,
            creature,
            ZoneKind::Battlefield,
            None,
            role,
            u64::from(player.0),
        );
    }
    let creatures = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let host = *creatures
        .iter()
        .find(|object| {
            engine.current_characteristics(**object).unwrap().controller == Some(PlayerId(2))
        })
        .unwrap();
    let survivor = *creatures.iter().find(|object| **object != host).unwrap();
    let aura = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
    let mut driver = Driver::new();
    driver.next_command = 10;
    driver.cast_target(&mut engine, PlayerId(1), aura, crate::Target::Object(host));
    driver.resolve(&mut engine);
    let kill = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, KILL);
    driver.cast_target(&mut engine, PlayerId(1), kill, crate::Target::Object(host));
    driver.pass_window(&mut engine);
    assert!(matches!(
        driver.pass_holder(&mut engine),
        crate::MagicOutcome::Committed(_)
    ));
    let crate::MagicOutcome::SuspendedObjectChoice(decision) = driver.pass_holder(&mut engine)
    else {
        panic!("mandatory attachment choice");
    };
    assert_eq!(decision.player, PlayerId(2));
    assert_eq!(decision.candidates, vec![survivor]);
    assert!(!engine.object_choice_can_cancel());
    driver.checkpoint(&engine);
    let before = engine.serialization_record();
    assert!(matches!(
        driver.submit(
            &mut engine,
            PlayerId(1),
            decision.choose(survivor).unwrap(),
            String::new()
        ),
        crate::MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.serialization_record(), before);
    assert!(matches!(
        driver.submit(&mut engine, PlayerId(2), decision.cancel(), String::new()),
        crate::MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.serialization_record(), before);
    driver.commit(&mut engine, PlayerId(2), decision.choose(survivor).unwrap());
    let returned = object_in(&engine, None, ZoneKind::Battlefield, AURA);
    assert_eq!(
        engine.current_characteristics(returned).unwrap().controller,
        Some(PlayerId(2))
    );
    assert!(engine.stack_objects().is_empty());
}
