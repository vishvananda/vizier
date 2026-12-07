use super::test_support::{CARDS, setup_battlefield};
use vizier_core::MatchId;

const TRAMPLE_LORD: &str = "00000000-0000-4000-8000-000000009511";
const SHROUD_LORD: &str = "00000000-0000-4000-8000-000000009512";
const SLIVER: &str = "00000000-0000-4000-8000-000000009513";
const OUTSIDER: &str = "00000000-0000-4000-8000-000000009514";

pub(super) fn assert_subtype_keywords_reach_both_controllers_and_only_matching_permanents() {
    let cards = format!(
        "{CARDS}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009511","name":"Generic Trample Lord","layout":"normal","mana_cost":"{1}{R}","type_line":"Creature — Sliver","oracle_text":"All Sliver creatures have trample.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009512","name":"Generic Shroud Lord","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Sliver","oracle_text":"All Slivers have shroud.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009513","name":"Generic Sliver Subject","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Sliver","oracle_text":"","power":"2","toughness":"2"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009514","name":"Generic Outsider","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Goblin","oracle_text":"","power":"2","toughness":"2"}"#,
    );
    let (engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"subtype-grants!!"),
        &cards,
        &[SLIVER, OUTSIDER],
        &[TRAMPLE_LORD, SHROUD_LORD],
    );
    let keywords = &engine.pack.catalog().registries.keywords;
    let trample = keywords.id_for("Trample").expect("Trample keyword");
    let shroud = keywords.id_for("Shroud").expect("Shroud keyword");
    for object in [first[0], second[0], second[1]] {
        let current = engine
            .current_characteristics(object)
            .expect("Sliver characteristics");
        assert!(
            current.keywords.contains(&trample),
            "{object:?} lacks trample"
        );
        assert!(
            current.keywords.contains(&shroud),
            "{object:?} lacks shroud"
        );
    }
    let outsider = engine
        .current_characteristics(first[1])
        .expect("outsider characteristics");
    assert!(!outsider.keywords.contains(&trample));
    assert!(!outsider.keywords.contains(&shroud));
}
