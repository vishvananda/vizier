//! The conditions that each place reads through one owner, and the gaps that
//! the others name.

use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, ProgramKind, ValueType};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowering, NodeCapability};
use super::tests::probe_source;
use crate::gather::Gather as _;

/// Every refusal of the probe. Empty when node lowering admits it.
fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .audit_nodes(&probe_source(type_line, text))
        .expect("readable faces")
        .iter()
        .flat_map(|audit| &audit.refusals)
        .map(|refusal| refusal.capability)
        .gather()
}

fn admitted(type_line: &str, text: &str) {
    let refused = refusals(type_line, text);
    assert!(refused.is_empty(), "{text}: {refused:?}");
}

fn refused(type_line: &str, text: &str, capability: NodeCapability) {
    let refused = refusals(type_line, text);
    assert!(refused.contains(&capability), "{text}: {refused:?}");
}

/// The condition program of the one ability of a land.
fn entry_condition(text: &str) -> Option<Program> {
    let mut source = probe_source("Land", text);
    source.mana_cost = Some(String::new());
    let rules = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&source, &rules)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert_eq!(card.abilities.len(), 1, "{text}");
    card.abilities[0].condition_program.clone()
}

fn parameters(program: &Program) -> Vec<ValueType> {
    program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type)
        .gather()
}

#[test]
fn an_entry_condition_without_a_fixed_exception_is_the_ability_program() {
    let either = entry_condition("This land enters tapped unless you control a Swamp or a Forest.")
        .expect("a condition program");
    assert_eq!(either.kind, ProgramKind::TriggerCondition);
    assert_eq!(parameters(&either), [ValueType::Player]);

    // "Other" leaves out the entering permanent, so the program takes it.
    let others = entry_condition(
        "This land enters tapped unless you control three or more other Mountains.",
    )
    .expect("a condition program");
    assert_eq!(parameters(&others), [ValueType::Object, ValueType::Player]);
}

#[test]
fn the_catalog_keeps_the_entry_condition_beside_the_replacement() {
    let rules = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(
            &probe_source(
                "Land",
                "This land enters tapped unless you control a Swamp or a Forest.",
            ),
            &rules,
        )
        .expect("a compiled land");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("valid");
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| ability.programs.replacement.is_some())
        .expect("a replacement");
    assert!(ability.programs.condition.is_some());
}

#[test]
fn a_fixed_exception_keeps_its_own_operation() {
    assert!(
        entry_condition("This land enters tapped unless you control two or more other lands.")
            .is_none()
    );
}

#[test]
fn a_resolution_asks_whether_some_player_passes_by_the_extreme_number() {
    admitted(
        "Instant",
        "If an opponent has 10 or less life, draw a card.",
    );
    // An extreme number answers "greater" and "less", and no exact value.
    let instruction: ir::Instruction = serde_json::from_value(serde_json::json!({
        "kind":"If", "args": {
            "condition":{"kind":"ExistsPlayer","args":{
                "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}, "binding":0,
                "condition":{"kind":"Compare","args":{
                    "left":{"kind":"CountCounters","args":{"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"Bound","args":0}}},"kind":{"Named":"PoisonCounter"},"information":"CurrentOrLastKnown"}},
                    "test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"Constant","args":3}}}
                }}
            }}, "then":{"instructions":[]}, "otherwise":{"instructions":[]}
        }
    }))
    .expect("instruction");
    let mut scope = Scope {
        resolution: Resolution::Spell,
        extent: Extent::Whole,
        final_step: true,
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    assert!(
        super::flow::lower_at(&mut lowering, &mut scope, &[instruction], 0)
            .1
            .is_err()
    );
    let refusals = lowering.into_refusals();
    assert!(
        refusals.iter().any(|refusal| refusal.capability
            == NodeCapability::Engine("no test of some player in a resolving instruction")),
        "{refusals:?}"
    );
}

#[test]
fn a_departure_reads_the_part_of_the_turn() {
    admitted(
        "Creature — Dog",
        "When this creature dies during combat, create a 1/1 green Dog creature token.",
    );
}

#[test]
fn a_color_tied_for_most_common_is_a_static_program() {
    admitted(
        "Creature — Djinn",
        "This creature gets -2/-2 as long as red is the most common color among all permanents or is tied for most common.",
    );
}

#[test]
fn a_condition_without_an_engine_read_names_the_gap() {
    refused(
        "Creature — Warrior",
        "Whenever this creature attacks, if it's not the first turn of the game, untap it.",
        NodeCapability::Engine("turn number"),
    );
}
