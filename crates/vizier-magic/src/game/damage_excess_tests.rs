//! The excess of damage is read before the damage (rule 120.10), and only
//! while an ability counts it.
use super::excess_before;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, GameInt, ObjectReference,
};
use vizier_core::{MatchId, ObjectId};

const WATCHER: &str = "00000000-0000-4000-8000-000000004471";
const BEAR: &str = "00000000-0000-4000-8000-000000004472";
const WATCHER_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004471","name":"Generic Excess Watcher","layout":"normal","type_line":"Creature","oracle_text":"Whenever a creature an opponent controls is dealt excess damage, you gain 1 life.","power":"1","toughness":"4"}"#;
const BEAR_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004472","name":"Generic Excess Bear","layout":"normal","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#;

fn five_damage(target: ObjectId) -> DamageEvent {
    DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(target),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Object {
                object: target,
                amount: GameInt::new(5),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    }
}

#[test]
fn a_release_with_no_excess_watch_derives_nothing() {
    let cards = format!("{CARDS}\n{BEAR_CARD}");
    let (engine, _, _, _, bears) =
        setup_battlefield(MatchId(*b"excess-unwatched"), &cards, &[], &[BEAR]);
    let damage = five_damage(bears[0]);

    crate::state::profile::begin_transition_counts();
    let excess = excess_before(engine.rules_query(), &damage).unwrap();
    let counts = crate::state::profile::finish_transition_counts();

    assert!(excess.is_empty());
    assert_eq!(counts.characteristic_derivations, 0);
}

#[test]
fn excess_is_read_in_a_release_with_a_watcher() {
    // A card that enters later can count the damage of this turn.
    let cards = format!("{CARDS}\n{WATCHER_CARD}\n{BEAR_CARD}");
    let (engine, _, _, _, bears) =
        setup_battlefield(MatchId(*b"excess-no-watch!"), &cards, &[], &[BEAR]);
    let excess = excess_before(engine.rules_query(), &five_damage(bears[0])).unwrap();
    assert_eq!(excess.into_iter().collect::<Vec<_>>(), [(bears[0], 3)]);

    let (engine, _, _, _, bears) =
        setup_battlefield(MatchId(*b"excess-watched!!"), &cards, &[WATCHER], &[BEAR]);
    let excess = excess_before(engine.rules_query(), &five_damage(bears[0])).unwrap();
    assert_eq!(excess.into_iter().collect::<Vec<_>>(), [(bears[0], 3)]);
}
