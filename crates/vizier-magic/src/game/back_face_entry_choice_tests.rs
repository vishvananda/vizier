//! A permanent spell cast as a back face asks the entry choice of that face
//! (rules 614.12a and 712.8).
use super::test_support::{Driver, assert_recipient_roots, engine_with_card_source, object_in};
use super::{MagicCommand, MagicOutcome};
use crate::state::ZoneKind;
use vizier_core::MatchId;

const GOD: &str = "00000000-0000-4000-8000-000000000977";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000977","name":"Generic God // Generic Crest","layout":"modal_dfc","card_faces":[{"name":"Generic God","mana_cost":"{0}","type_line":"Creature — God","oracle_text":"","power":"2","toughness":"2"},{"name":"Generic Crest","mana_cost":"{0}","type_line":"Artifact","oracle_text":"As this artifact enters, choose a creature type."}],"keywords":[]}"#;

#[test]
fn the_entry_choice_of_a_back_face_is_asked_when_that_face_resolves() {
    let deck = [GOD; 8];
    let mut engine = engine_with_card_source(MatchId(*b"back-face-choice"), CARDS, &deck, &deck);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let object = object_in(&engine, Some(player), ZoneKind::Hand, GOD);
    driver.commit(&mut engine, player, MagicCommand::PlayBackFace { object });
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedModes(choice) = outcome else {
        panic!("creature type decision: {outcome:?}");
    };
    assert!(!choice.modes.is_empty());
    assert_recipient_roots(&engine);
}
