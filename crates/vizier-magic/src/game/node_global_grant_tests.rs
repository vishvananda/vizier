//! A static keyword grant applies only to its selected permanents (rule 604.1).
use super::test_support::{BEARS, CARDS, FOREST, oracle_fixture_pack, setup_battlefield_with_pack};
use vizier_core::MatchId;

#[test]
fn other_legendary_permanents_receive_the_keyword() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f511";
    const LEGEND: &str = "00000000-0000-4000-8000-00000000f512";
    let source = serde_json::json!({"oracle_id": SOURCE, "name": "Granting Relic",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Legendary Artifact",
        "oracle_text": "Other legendary permanents you control have indestructible."});
    let legend = serde_json::json!({"oracle_id": LEGEND, "name": "Legendary Ally",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Legendary Creature — Human",
        "power": "2", "toughness": "2", "oracle_text": ""});
    let bears = CARDS.lines().find(|line| line.contains(BEARS)).unwrap();
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = oracle_fixture_pack(&format!("{source}\n{legend}\n{bears}\n{forest}"));
    let (engine, _, _, own, opponent) = setup_battlefield_with_pack(
        MatchId([101; 16]),
        pack,
        &[SOURCE, LEGEND, BEARS],
        &[LEGEND],
    );
    let keyword = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Indestructible")
        .unwrap();
    let has_keyword = |object| {
        engine
            .current_characteristics(object)
            .unwrap()
            .keywords
            .contains(&keyword)
    };
    assert!(!has_keyword(own[0]), "the source is excluded");
    assert!(
        has_keyword(own[1]),
        "another controlled legendary permanent is protected"
    );
    assert!(!has_keyword(own[2]), "a nonlegendary permanent is excluded");
    assert!(
        !has_keyword(opponent[0]),
        "an opponent's permanent is excluded"
    );
}
