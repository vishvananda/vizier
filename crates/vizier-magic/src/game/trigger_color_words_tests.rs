//! A trigger takes the changed color words of its source as it is put on the
//! stack, and each player rebuilds it there (rules 603.3a and 612.1).
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_card_source, move_to_zone, object_in,
};
use super::{MagicCommand, MagicOutcome, Target};
use crate::state::{
    Color, DamageState, ObjectRole, PermanentState, TextWordSubstitution, TypedValue, ZoneKind,
};
use vizier_core::{CheckedI64, MatchId};

const TOMB: &str = "00000000-0000-4000-8000-000000000978";
const SHIFT: &str = "00000000-0000-4000-8000-000000000979";
const ELF: &str = "00000000-0000-4000-8000-00000000097a";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000978","name":"Generic Tomb","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Whenever a creature you control enters, you may have this artifact become a 3/3 white Angel artifact creature with flying until end of turn."}
{"oracle_id":"00000000-0000-4000-8000-000000000979","name":"Generic Color Shift","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Change the text of target spell or permanent by replacing all instances of one color word with another."}
{"oracle_id":"00000000-0000-4000-8000-00000000097a","name":"Generic Elf","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#;

#[test]
fn a_stacked_trigger_with_a_changed_color_word_is_rebuilt_for_each_player() {
    let deck = [TOMB, SHIFT, ELF, TOMB, SHIFT, ELF, ELF, ELF];
    let mut engine = engine_with_card_source(MatchId(*b"trigger-colorwrd"), CARDS, &deck, &deck);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let tomb = object_in(&engine, Some(player), ZoneKind::Hand, TOMB);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        tomb,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: timestamp,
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
        driver.next_command,
    );
    let tomb = object_in(&engine, None, ZoneKind::Battlefield, TOMB);
    let shift = object_in(&engine, Some(player), ZoneKind::Hand, SHIFT);
    driver.cast_target(&mut engine, player, shift, Target::Object(tomb));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedTextWord(decision) = outcome else {
        panic!("text word decision: {outcome:?}");
    };
    let command = decision
        .choose(TextWordSubstitution::Color {
            from: Color::White,
            to: Color::Black,
        })
        .expect("two colors");
    driver.commit(&mut engine, player, command);
    let elf = object_in(&engine, Some(player), ZoneKind::Hand, ELF);
    driver.commit(&mut engine, player, MagicCommand::CastSpell { object: elf });
    // The Elf resolves and the trigger takes its place on the stack, so the
    // stack does not shrink. Its "may" is asked only as it resolves.
    driver.pass_window(&mut engine);
    object_in(&engine, None, ZoneKind::Battlefield, ELF);
    let trigger = *engine.stack_objects().last().expect("trigger");
    assert!(
        engine
            .stack_ability(trigger)
            .expect("stacked trigger")
            .captured
            .contains(&TypedValue::Color(Color::Black))
    );
    assert_recipient_roots(&engine);
}
