//! A choice of objects during resolution (rules 608.2c and 608.2d).

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation};

use super::CompilePath;
use super::bindings::Scope;
use super::choose_domain;
use super::context::Lowering;
use super::tests::probe_source;

/// The card, if each of its abilities lowers, after the artifact admits it.
fn compiled(type_line: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut source = probe_source(type_line, text);
    source.mana_cost = Some("{1}{B}".to_owned());
    if type_line.starts_with("Creature") {
        source.power = Some("2".into());
        source.toughness = Some("2".into());
    }
    let (path, result) = grammar.compile_with_path(&source, &rules);
    let card = result.unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

/// How often the card's programs apply the action.
fn applies(card: &crate::CompiledCard, action: ActionKind) -> usize {
    fn count(operations: &[Operation], action: ActionKind) -> usize {
        operations
            .iter()
            .map(|operation| {
                let own = usize::from(matches!(
                    operation,
                    Operation::ApplyAction { kind, .. } if *kind == action
                ));
                let nested = if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = operation
                {
                    count(then_operations, action) + count(else_operations, action)
                } else if let Operation::ForEach { operations, .. } = operation {
                    count(operations, action)
                } else {
                    0
                };
                own + nested
            })
            .sum()
    }
    card.abilities
        .iter()
        .map(|ability| count(&ability.program.operations, action))
        .sum()
}

#[test]
fn a_card_of_a_revealed_hand_is_chosen_and_then_acted_on() {
    for text in [
        "Target opponent reveals their hand. You choose a noncreature, nonland card from it. That player discards that card.",
        "Target player reveals their hand. You choose a nonland card from it. That player discards that card. You lose 2 life.",
        "Target opponent reveals their hand. You choose a nonland card from it and exile that card.",
    ] {
        let card = compiled("Sorcery", text);
        assert_eq!(applies(&card, ActionKind::ObjectSelection), 1, "{text}");
    }
}

#[test]
fn a_milled_card_is_chosen_from_the_cards_that_arrived() {
    let text =
        "Mill four cards, then you may return a permanent card from among them to your hand.";
    let card = compiled("Instant", text);
    assert_eq!(applies(&card, ActionKind::ObjectSelection), 1);
}

#[test]
fn a_hand_that_nobody_revealed_is_not_a_public_choice() {
    let offered = |owner: &str| {
        let hand: ir::ObjectSet = serde_json::from_value(serde_json::json!({
            "kind":"Zone","args":{
                "scope":{"Players":{"players":{"kind":"One","args":{"kind":owner}},"zone":"Hand"}},
                "kind":"Card","filter":{"kind":"Any"}}}))
        .unwrap();
        let mut lowering = Lowering::default();
        let mut scope = Scope::default();
        let Ok(chooser) =
            choose_domain::chooser(&mut lowering, &mut scope, &ir::PlayerRef::AbilityController)
        else {
            return false;
        };
        choose_domain::candidates(&mut lowering, &mut scope, chooser, &hand).is_ok()
    };
    assert!(offered("AbilityController"));
    assert!(!offered("Active"));
}

#[test]
fn a_named_chooser_sees_their_own_hand_but_two_opponents_are_not_one() {
    let opponent = serde_json::json!({"kind":"OneOf","args":{
        "kind":"OpponentsOf","args":{"kind":"AbilityController"}}});
    let offered = |player: serde_json::Value| {
        let hand: ir::ObjectSet = serde_json::from_value(serde_json::json!({
            "kind":"Zone","args":{
                "scope":{"Players":{"players":{"kind":"One","args":player},"zone":"Hand"}},
                "kind":"Card","filter":{"kind":"Any"}}}))
        .unwrap();
        let player: ir::PlayerRef = serde_json::from_value(player).unwrap();
        let mut lowering = Lowering::default();
        let mut scope = Scope::default();
        let Ok(chooser) = choose_domain::chooser(&mut lowering, &mut scope, &player) else {
            return false;
        };
        choose_domain::candidates(&mut lowering, &mut scope, chooser, &hand).is_ok()
    };
    assert!(offered(serde_json::json!({"kind":"Active"})));
    assert!(!offered(opponent));
}

#[test]
fn a_random_choice_is_drawn_by_the_game() {
    let text = "{T}: Choose a creature card at random from target opponent's graveyard. Put that card onto the battlefield under your control.";
    let card = compiled("Creature \u{2014} Angel", text);
    assert_eq!(applies(&card, ActionKind::ObjectSelection), 1);
}

#[test]
fn a_condition_on_the_chosen_set_is_stated_once() {
    for text in [
        "Choose any number of creatures with different powers. Destroy those creatures.",
        "Choose a land of each basic land type, then destroy those lands.",
    ] {
        let card = compiled("Sorcery", text);
        assert_eq!(applies(&card, ActionKind::ObjectSelection), 1, "{text}");
    }
}

#[test]
fn a_condition_without_a_set_test_is_refused() {
    let constraint = |printed: ir::SelectionConstraint| {
        choose_domain::constraints(&mut Lowering::default(), &[printed]).is_ok()
    };
    assert!(constraint(ir::SelectionConstraint::DifferentControllers));
    assert!(constraint(ir::SelectionConstraint::DifferentOwners));
    assert!(constraint(ir::SelectionConstraint::OneForEachCardType(
        ir::CardTypeDomain::Permanent
    )));
    assert!(!constraint(ir::SelectionConstraint::Unpicked));
}

#[test]
fn the_named_player_chooses_from_what_that_player_sees() {
    for (type_line, text) in [
        (
            "Creature \u{2014} Rat",
            "When this creature enters, target opponent puts a card from their hand on top of their library.",
        ),
        (
            "Sorcery",
            "Target opponent exiles a creature they control and their graveyard.",
        ),
    ] {
        let card = compiled(type_line, text);
        assert_eq!(applies(&card, ActionKind::ObjectSelection), 1, "{text}");
    }
}

#[test]
fn every_object_except_a_chosen_one_is_a_set() {
    let text = "Choose a creature you control, then destroy all other creatures.";
    let card = compiled("Sorcery", text);
    assert_eq!(applies(&card, ActionKind::ObjectSelection), 1);
}
