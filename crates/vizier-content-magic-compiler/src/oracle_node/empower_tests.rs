//! "Empower Jace N", from the reminder text of the printed cards.

use vizier_rules::{ActionKind, Operation, ProposalKind};

use super::CompilePath;
use crate::{CardSource, CompiledCard, OracleGrammarCompiler, PermanentType};

fn source(text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000070155", "name": "Jace Probe",
        "layout": "normal", "mana_cost": "{0}", "type_line": "Sorcery",
        "oracle_text": text, "keywords": ["Empower Jace"],
    }))
    .unwrap()
}

fn compile(text: &str) -> CompiledCard {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source(text), &ruleset);
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card.clone()], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
    card
}

/// The order of the token creation, the choice and the counters. The chosen
/// permanents change in one batch, so the counters stand inside its blocks.
fn steps(card: &CompiledCard) -> Vec<&'static str> {
    fn visit(operations: &[Operation], found: &mut Vec<&'static str>) {
        for operation in operations {
            if matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            ) {
                found.push("create");
            } else if matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ObjectSelection,
                    ..
                }
            ) {
                found.push("choose");
            } else if matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            ) {
                found.push("counters");
            }
            for block in vizier_rules::register_flow::blocks(operation) {
                visit(block, found);
            }
        }
    }
    let mut found = Vec::new();
    for ability in &card.abilities {
        visit(&ability.program.operations, &mut found);
    }
    found
}

#[test]
fn empower_creates_a_missing_token_then_puts_counters_on_a_chosen_one() {
    let card = compile("Empower Jace 2.");
    assert_eq!(steps(&card), ["create", "choose", "counters"]);
    let tokens = card
        .abilities
        .iter()
        .flat_map(|ability| &ability.tokens)
        .collect::<Vec<_>>();
    let [token] = tokens.as_slice() else {
        panic!("one token definition: {tokens:?}");
    };
    assert_eq!(token.permanent_types, [PermanentType::Planeswalker]);
    assert_eq!(token.subtypes, ["Jace"]);
    assert_eq!(token.abilities.len(), 2);
}

#[test]
fn empower_follows_an_earlier_instruction() {
    let card = compile("Draw a card. Empower Jace 1.");
    assert_eq!(steps(&card), ["create", "choose", "counters"]);
}

#[test]
fn a_replacement_of_empowering_stays_refused() {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let text = "If you would empower Jace, you may instead put that many loyalty counters on a \
                Jace you control.";
    let mut enchantment = source(text);
    enchantment.type_line = Some("Enchantment".to_owned());
    let (_, card) = compiler.compile_with_path(&enchantment, &ruleset);
    assert!(card.is_err(), "{text}");
}
