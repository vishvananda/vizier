use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::{ModeId, ZoneKind};
use crate::{MagicCommand, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

pub(super) fn run() {
    legend_survivor_choice_preserves_entry_modes_and_their_root_command();
    source_bound_modal_tap_then_draw_survives_checkpoint_and_draws_once();
}

fn legend_survivor_choice_preserves_entry_modes_and_their_root_command() {
    const HERO: &str = "00000000-0000-4000-8000-00000000d053";
    const LAND: &str = "00000000-0000-4000-8000-00000000d052";
    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d053","name":"Generic Legendary Draw Source","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human","power":"2","toughness":"2","oracle_text":"When this creature enters, choose one —\n• Create a 1/1 colorless Robot Hero artifact creature token with flying.\n• Draw a card."}
{"oracle_id":"00000000-0000-4000-8000-00000000d052","name":"Generic Library Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#;
    let a = PlayerId(1);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"legend-mode-draw"),
        cards,
        &[LAND, LAND, HERO, HERO],
        &[LAND, LAND, LAND],
        2,
    );
    let mut driver = Driver::new();
    let first = object_in(&engine, Some(a), ZoneKind::Hand, HERO);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: first });
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedModes(modes) = driver.pass_holder(&mut engine) else {
        panic!("first entry modes");
    };
    driver.checkpoint(&engine);
    driver.commit(&mut engine, a, modes.choose_one(ModeId(1)).unwrap());
    driver.resolve(&mut engine);
    let survivor = object_in(&engine, None, ZoneKind::Battlefield, HERO);
    let second = object_in(&engine, Some(a), ZoneKind::Hand, HERO);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: second });
    driver.resolve(&mut engine);
    // Resolution commits while opening the state-based choice at its boundary.
    let legend = engine
        .pending_object_choice_decision()
        .expect("legend survivor");
    let root = engine.pending_command_id().expect("legend root command");
    driver.next_command = root.0;
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        a,
        legend.choose(survivor).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedModes(modes) = outcome else {
        panic!("entry modes after legend choice: {outcome:?}");
    };
    assert_eq!(engine.pending_command_id(), Some(root));
    // The entering source has left, but its trigger and transaction still exist.
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
            .len(),
        1
    );
    driver.checkpoint(&engine);
    driver.commit(&mut engine, a, modes.choose_one(ModeId(2)).unwrap());
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(a)))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(a)))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        2
    );
    driver.checkpoint(&engine);
}

fn source_bound_modal_tap_then_draw_survives_checkpoint_and_draws_once() {
    const SPELL: &str = "00000000-0000-4000-8000-00000000d051";
    const LAND: &str = "00000000-0000-4000-8000-00000000d052";
    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d051","name":"Generic Modal Source Draw","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose two —\n• Tap all creatures your opponents control.\n• Draw a card."}
{"oracle_id":"00000000-0000-4000-8000-00000000d052","name":"Generic Library Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#;
    let a = PlayerId(1);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"modal-sourc-draw"),
        cards,
        &[LAND, LAND, SPELL],
        &[LAND, LAND],
        1,
    );
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    let library_before = engine
        .objects_in(engine.location(ZoneKind::Library, Some(a)))
        .len();
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        a,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    ) else {
        panic!("modal choice");
    };
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        modes.choose_modes(vec![ModeId(2), ModeId(1)]).unwrap(),
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(a)))
            .len(),
        library_before - 1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(a)))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
            .len(),
        1
    );
    driver.checkpoint(&engine);
}
