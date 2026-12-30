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

// The complete grammar 0.36.1 reading, independent of the grammar installed
// when this compiler test is run.
const RETRIBUTION_V248: &str = r#"{"abilities":[{"args":{"announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[{"CommonProperty":"Controllers"}],"count":{"Exactly":{"args":2,"kind":"Constant"}},"distribute":null,"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"OpponentsOf"},"kind":"ControlledBy"}],"kind":"AllOf"},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0}]},"body":{"instructions":[{"args":{"operation":{"args":{"constraints":[],"count":{"AsManyAsCan":{"args":1,"kind":"Constant"}},"objects":{"args":0,"kind":"Targets"},"player":{"args":{"args":{"args":0,"kind":"Targets"},"kind":"Objects"},"kind":"PlayerOrControllerOf"}},"kind":"ChooseObjects"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":{"left":{"args":{"args":0,"kind":"Selected"},"kind":"CountObjects"},"test":{"args":{"comparison":"Equal","value":{"args":1,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"args":{"choose":null,"objects":{"args":0,"kind":"Selected"},"players":{"args":{"args":0,"kind":"Performer"},"kind":"One"}},"kind":"Sacrifice"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"placements":[{"amount":{"args":1,"kind":"Constant"},"kind":{"PowerToughness":[-1,-1]},"recipients":{"args":{"args":0,"kind":"Unselected"},"kind":"Objects"},"selection":null}]},"kind":"PutCounters"},"result":4294967294},"kind":"Effect"}]}},"kind":"If"}]}},"kind":"Spell"}],"characteristics":{"card_types":["Sorcery"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":2},{"Color":"Red"},{"Color":"Red"}],"power_toughness":null,"subtypes":[],"supertypes":[]},"name":"Retribution","schema_version":248}"#;

fn retribution_reading() -> serde_json::Value {
    serde_json::from_str(RETRIBUTION_V248).unwrap()
}

fn retribution_lower(
    value: serde_json::Value,
) -> Result<super::NodeAbility, Vec<super::NodeRefusal>> {
    let card: ir::Card = serde_json::from_value(value).expect("typed reading");
    super::lower_in(0, &card.abilities[0], &card)
}

fn retribution_blocks<'a>(operations: &'a [Operation], out: &mut Vec<&'a Operation>) {
    for operation in operations {
        out.push(operation);
        for block in vizier_rules::register_flow::blocks(operation) {
            retribution_blocks(block, out);
        }
    }
}

#[test]
fn retribution_choice_captures_both_sets_before_the_guarded_effects() {
    use vizier_rules::{
        ActionKind, ChoosingPlayers, CounterKind, IntegerComparison, ProposalKind, QueryKind,
        SELECTED_OBJECTS_CAPTURE, SelectorKind, UNSELECTED_OBJECTS_CAPTURE,
    };

    let super::NodeAbility::Spell(body) = retribution_lower(retribution_reading())
        .unwrap_or_else(|refusals| panic!("reading refused: {refusals:?}"))
    else {
        panic!("expected a spell");
    };
    let [target] = body.targets.as_slice() else {
        panic!("one target group")
    };
    assert_eq!((target.minimum, target.maximum), (2, 2));
    assert!(target.distinct);
    assert!(matches!(
        &target.predicate,
        crate::TargetSpecPredicate::SameController(_)
    ));

    let ops = &body.program.operations;
    let (legal_at, legal) = ops
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            let Operation::Select {
                out,
                selector: SelectorKind::LegalTargetsInGroup,
                ..
            } = op
            else {
                return None;
            };
            Some((at, *out))
        })
        .expect("legal target group");
    let (objects_at, candidates) = ops
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsFromTargets,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            (inputs.as_slice() == [legal]).then_some((at, *out))
        })
        .expect("objects from legal targets");
    let (choice_at, inputs) = ops
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            let Operation::ApplyAction {
                kind: ActionKind::PlayersObjectSelection,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            Some((at, inputs))
        })
        .expect("controller's choice");
    assert!(legal_at < objects_at && objects_at < choice_at);
    assert_eq!(inputs[2], candidates);
    let constant = |register| {
        ops.iter().find_map(|op| {
            let Operation::ConstInt { out, value } = op else {
                return None;
            };
            (*out == register).then_some(*value)
        })
    };
    assert_eq!(constant(inputs[1]), Some(ChoosingPlayers::All.operand()));
    assert_eq!(
        [
            constant(inputs[3]),
            constant(inputs[4]),
            constant(inputs[5])
        ],
        [Some(1), Some(1), Some(0)]
    );
    let capture = |tag| {
        ops.iter()
            .enumerate()
            .find_map(|(at, op)| {
                let Operation::LoadCapture { out, capture_tag } = op else {
                    return None;
                };
                (*capture_tag == tag).then_some((at, *out))
            })
            .expect("choice capture")
    };
    let (chosen_at, chosen) = capture(SELECTED_OBJECTS_CAPTURE);
    let (unchosen_at, unchosen) = capture(UNSELECTED_OBJECTS_CAPTURE);
    assert_ne!(chosen, unchosen);
    assert!(choice_at < chosen_at && choice_at < unchosen_at);
    let (count_at, count) = ops
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            let Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } = op
            else {
                return None;
            };
            (inputs.as_slice() == [chosen]).then_some((at, *out))
        })
        .expect("count of the chosen set");
    let (compare_at, condition) = ops
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            let Operation::CompareInt {
                out,
                comparison: IntegerComparison::Equal,
                left,
                right,
            } = op
            else {
                return None;
            };
            ((*left == count && constant(*right) == Some(1))
                || (*right == count && constant(*left) == Some(1)))
            .then_some((at, *out))
        })
        .expect("chosen count equals one");
    let (branch_at, then_ops, else_ops) = ops
        .iter()
        .enumerate()
        .find_map(|(at, op)| {
            let Operation::If {
                condition: guard,
                then_operations,
                else_operations,
            } = op
            else {
                return None;
            };
            (*guard == condition).then_some((at, then_operations, else_operations))
        })
        .expect("choice guard");
    assert!(
        chosen_at < count_at
            && unchosen_at < branch_at
            && count_at < compare_at
            && compare_at < branch_at
    );
    let mut all = Vec::new();
    retribution_blocks(ops, &mut all);
    assert_eq!(
        all.iter()
            .filter(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::BatchSacrifice,
                    ..
                }
            ))
            .count(),
        1
    );
    assert_eq!(
        all.iter()
            .filter(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            ))
            .count(),
        1
    );
    let mut inside = Vec::new();
    retribution_blocks(then_ops, &mut inside);
    let mut outside = Vec::new();
    retribution_blocks(else_ops, &mut outside);
    assert!(!outside.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::BatchSacrifice,
            ..
        } | Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
    assert!(inside.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::BatchSacrifice, inputs, .. }
            if inputs.as_slice() == [chosen])));
    assert!(inside.iter().any(|op| matches!(op,
        Operation::ForEach { collection, item, operations, .. } if *collection == unchosen && {
            let mut nested = Vec::new();
            retribution_blocks(operations, &mut nested);
            nested.iter().any(|op| matches!(op,
                Operation::AsTarget { out, input } if *input == *item &&
                    nested.iter().any(|proposal| matches!(proposal,
                        Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
                            if inputs.first() == Some(out) && inputs.len() == 3 &&
                                inside.iter().any(|number| matches!(number,
                                    Operation::ConstInt { out, value: 1 } if *out == inputs[2])) &&
                                inside.iter().any(|kind| matches!(kind,
                                    Operation::ConstInt { out, value }
                                        if *out == inputs[1] && *value == CounterKind::MinusOneMinusOne.runtime_tag()))
                    ))))
        })));
}

#[test]
fn retribution_rejects_unbound_choice_operands() {
    let replacements = [
        (
            "/abilities/0/args/body/instructions/0/args/operation/args/objects/args",
            1,
        ),
        (
            "/abilities/0/args/body/instructions/0/args/operation/args/player/args/args/args",
            1,
        ),
        (
            "/abilities/0/args/body/instructions/1/args/condition/args/left/args/args",
            9,
        ),
        (
            "/abilities/0/args/body/instructions/1/args/then/instructions/0/args/operation/args/objects/args",
            9,
        ),
        (
            "/abilities/0/args/body/instructions/1/args/then/instructions/0/args/operation/args/players/args/args",
            9,
        ),
        (
            "/abilities/0/args/body/instructions/1/args/then/instructions/1/args/operation/args/placements/0/recipients/args/args",
            9,
        ),
    ];
    for (path, replacement) in replacements {
        let mut reading = retribution_reading();
        *reading.pointer_mut(path).expect("fixture operand") = replacement.into();
        assert!(
            retribution_lower(reading).is_err(),
            "accepted unbound operand: {path}"
        );
    }
}

#[test]
fn retribution_does_not_confuse_same_owner_with_same_controller() {
    let mut reading = retribution_reading();
    *reading
        .pointer_mut("/abilities/0/args/announcement/targets/0/constraints/0/CommonProperty")
        .expect("target relation") = "Owners".into();
    let result = retribution_lower(reading);
    if result.is_err() {
        return;
    }
    let Ok(super::NodeAbility::Spell(body)) = result else {
        panic!("expected a spell or refusal");
    };
    assert!(!matches!(
        &body.targets[0].predicate,
        crate::TargetSpecPredicate::SameController(_)
    ));
}
