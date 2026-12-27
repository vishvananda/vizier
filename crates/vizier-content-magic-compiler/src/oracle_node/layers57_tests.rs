//! Printed readings of static abilities, each with a near miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000005701", "name":"Printed Reading",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// Rule 702.41a counts permanents of any printed subtype.
#[test]
fn affinity_names_any_permanent_subtype() {
    for text in [
        "Affinity for Foods",
        "Enchantment spells you cast have affinity for Auras.",
    ] {
        assert!(compiles("Creature — Ogre", text), "{text}");
    }
    assert!(!compiles("Creature — Ogre", "Affinity for Lessons"));
}

/// A level bar prints each rule of its level on its own line (rule 716.2a).
#[test]
fn class_level_holds_two_player_rules() {
    let class = "{1}{G}: Level 2\nYou may look at the top card of your library any time.\nYou may cast creature spells from the top of your library.\n{3}{G}: Level 3\nYou have no maximum hand size.";
    assert!(compiles("Enchantment — Class", class));
    let keyword = "{1}{G}: Level 2\nFlying\n{3}{G}: Level 3\nYou have no maximum hand size.";
    assert!(!compiles("Enchantment — Class", keyword));
}

/// The band gates the grant of an ability (rule 711.2).
#[test]
fn level_band_grants_an_ability() {
    let text = "Level up {1}{G}\nLEVEL 1-4\n1/2\n{T}: Add {G}{G}.\nLEVEL 5+\n1/4\nElves you control have \"{T}: Add {G}{G}.\"";
    assert!(compiles("Creature — Elf", text));
}

/// A count of a kicked entry is read as the permanent enters (rule 614.1c).
#[test]
fn kicked_entry_holds_a_computed_count() {
    let counted = "Kicker {3}\nIf this creature was kicked, it enters with a +1/+1 counter on it for each nonbasic land your opponents control.";
    assert!(compiles("Creature — Construct", counted));
}

/// An added subtype may belong to another card type (rule 205.1b).
#[test]
fn a_land_copy_adds_a_land_subtype() {
    let text = "You may have this land enter tapped as a copy of any land card in a graveyard, except it's a Cave in addition to its other types.";
    assert!(compiles("Land", text));
}

/// A copy exception that sets the card types says all that "it's a creature"
/// of a named type says about them (rule 707.9d).
#[test]
fn a_copy_sets_card_types_once() {
    let text = "{6}: Create a token that's a copy of target creature card in a graveyard, except it's a 6/6 green Dinosaur creature with trample.";
    assert!(compiles("Artifact", text));
}

/// The granting symbol of a Station card gates a play permission too
/// (rule 721.2a).
#[test]
fn a_station_stage_holds_a_cast_permission() {
    let permission = "Station\n8+ | Flying\nOnce during each of your turns, you may cast a permanent spell from your graveyard by sacrificing a land in addition to paying its other costs.";
    assert!(compiles("Artifact — Spacecraft", permission));
    let other_rule = "Station\n8+ | You have no maximum hand size.";
    assert!(!compiles("Artifact — Spacecraft", other_rule));
}
