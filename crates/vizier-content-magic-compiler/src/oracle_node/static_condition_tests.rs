//! Conditions that read the source, its host, a player comparison and a Case
//! solve test.

use crate::gather::Gather as _;
use vizier_content_magic::{DefinitionCatalog, PermanentSetQuantifier};

use super::CompilePath;

fn source(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let card = source(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

/// The debug form of each guard program, one for each guarded change.
fn guards(type_line: &str, text: &str) -> Vec<String> {
    let catalog = catalog(type_line, text);
    catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| {
            let condition = contribution.condition.as_ref()?;
            let PermanentSetQuantifier::Program(program) = condition.quantifier else {
                return None;
            };
            Some(format!("{:?}", catalog.program(program).unwrap()))
        })
        .gather()
}

fn assert_guard(type_line: &str, text: &str, expected: &[&str]) {
    let guards = guards(type_line, text);
    assert!(!guards.is_empty(), "{text}");
    for guard in guards {
        for part in expected {
            assert!(guard.contains(part), "{text}: {part}: {guard}");
        }
    }
}

fn assert_refused(type_line: &str, text: &str) {
    assert!(source(type_line, text).is_err(), "{text}");
}

#[test]
fn a_designation_and_an_entry_are_facts_of_the_source() {
    assert_guard(
        "Creature",
        "As long as this creature is monstrous, it has hexproof and indestructible.",
        &["State(Monstrous)"],
    );
    assert_guard(
        "Creature",
        "This creature has indestructible as long as it entered this turn.",
        &["State(EnteredThisTurn)"],
    );
    assert_guard(
        "Enchantment — Aura",
        "Enchant creature you control\nAs long as this Aura entered this turn, enchanted creature has hexproof.",
        &["State(EnteredThisTurn)"],
    );
    assert_guard(
        "Creature",
        "As long as this creature was dealt damage this turn, it has flying.",
        &["State(WasDealtDamageThisTurn)"],
    );
    // No atom reads this.
    assert_refused(
        "Creature",
        "As long as this creature is saddled, it has flying.",
    );
}

#[test]
fn a_hand_size_is_compared_with_each_opponent() {
    assert_guard(
        "Creature",
        "As long as you have more cards in hand than each opponent, this creature gets +2/+2 and has flying.",
        &["PlayerHandSize", "PlayerExtreme", "GreaterThan"],
    );
    // The greatest number of an opponent is one read, so the test can be one
    // of two ways to hold.
    assert_guard(
        "Creature",
        "As long as you have more cards in hand than each opponent or you control no lands, this creature gets +1/+1.",
        &["PlayerExtreme"],
    );
}

#[test]
fn an_equipment_reads_the_creature_that_it_is_attached_to() {
    let guards = guards(
        "Artifact — Equipment",
        "Equipped creature gets +1/+1.\nAs long as equipped creature is a Human or an Angel, it has vigilance.\nEquip {2}",
    );
    assert!(!guards.is_empty());
    for guard in guards {
        assert!(guard.contains("AttachedObject"), "{guard}");
    }
    // A keyword is set in layer 6, after the guard is read (rule 613.1).
    assert_refused(
        "Artifact — Equipment",
        "As long as equipped creature has defender, it has vigilance.\nEquip {2}",
    );
}

#[test]
fn a_case_solves_by_a_condition_program() {
    let card = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a720",
        "name": "Color Case",
        "layout": "case",
        "mana_cost": "{G}",
        "type_line": "Enchantment — Case",
        "oracle_text": "When this Case enters, you gain 2 life.\nTo solve — There are five colors among permanents you control. (If unsolved, solve at the beginning of your end step.)\nSolved — At the beginning of combat on your turn, target creature you control gains flying until end of turn.",
        "keywords": ["Solved"],
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let program = format!("{:?}", card.abilities[1].condition_program);
    assert!(program.contains("Quality(Color)"), "{program}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_committed_crime_guards_a_static_ability() {
    use vizier_rules::PlayerFact;
    let value = format!("value: {} }}", PlayerFact::CrimesCommitted.tag());
    assert_guard(
        "Creature — Human",
        "This creature gets +2/+0 as long as you've committed a crime this turn.",
        &["PlayerFact", &value],
    );
}
