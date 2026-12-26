//! Graveyard cards are asked for count rules only in a release with a card
//! that states one there (rule 113.6b).
use crate::game::test_support::{CARDS, setup_battlefield};
use vizier_core::MatchId;

const HERE: &str = "00000000-0000-4000-8000-000000004481";
const THERE: &str = "00000000-0000-4000-8000-000000004482";
const HERE_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004481","name":"Generic Battlefield Counter","layout":"normal","type_line":"Creature","oracle_text":"Each other creature you control enters with an additional +1/+1 counter on it.","power":"1","toughness":"1"}"#;
const THERE_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004482","name":"Generic Graveyard Counter","layout":"normal","type_line":"Creature","oracle_text":"As long as this creature is in your graveyard, each Human creature you control enters with an additional +1/+1 counter on it.","power":"1","toughness":"1"}"#;

#[test]
fn a_release_without_a_graveyard_rule_visits_no_graveyard() {
    let cards = format!("{CARDS}\n{HERE_CARD}");
    let (engine, ..) = setup_battlefield(MatchId(*b"count-no-grave!!"), &cards, &[HERE], &[]);
    assert!(engine.pack.has_count_rules());
    assert!(!engine.pack.has_graveyard_count_rules());

    let cards = format!("{CARDS}\n{THERE_CARD}");
    let (engine, ..) = setup_battlefield(MatchId(*b"count-in-grave!!"), &cards, &[THERE], &[]);
    assert!(engine.pack.has_graveyard_count_rules());
}
