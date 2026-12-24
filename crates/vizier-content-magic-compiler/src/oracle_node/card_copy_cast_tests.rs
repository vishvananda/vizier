use super::super::{CompilePath, NodeAbility, context::Lowering, frame};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};

fn copy_ability() -> serde_json::Value {
    serde_json::from_str(r#"{"kind":"Triggered","args":{
        "announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
            "filter":{"kind":"AllOf","args":[{"kind":"AnyOf","args":[{"kind":"CardType","args":"Instant"},{"kind":"CardType","args":"Sorcery"}]},{"kind":"InZone","args":{"Players":{"players":{"kind":"One","args":{"kind":"EventSubject"}},"zone":"Graveyard"}}},{"kind":"Property","args":{"property":"ManaValue","test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"EventAmount"}}}}}]},
            "kind":{"Object":{"kind":"Card","zones":["Graveyard"]}},"players":null,"slot":0}]},
        "event":{"Damage":{"grouping":"Recipient","kind":"Combat","recipients":{"Players":{"kind":"All"}},"source_kind":"Permanent","sources":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},{"kind":"Token"}]},"subject":"Source"}},
        "intervening_if":null,"limits":{"per_turn":null,"total":null},
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"Move","args":{"destination":{"Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}},"objects":{"kind":"One","args":{"kind":"Target","args":{"index":0,"slot":0}}},"qualifiers":[]}}}},
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"CopyCards","args":{"actor":{"kind":"One","args":{"kind":"AbilityController"}},"objects":{"kind":"One","args":{"kind":"Result","args":{"index":0,"phase":"After","result":0}}},"times":{"kind":"Constant","args":1}}}}},
            {"kind":"Effect","args":{"result":2,"operation":{"kind":"PayCost","args":{"cost":{"parts":[{"PlayerAction":{"body":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"PlayCards","args":{"action":"CastSpell","actor":{"kind":"One","args":{"kind":"AbilityController"}},"cards":{"kind":"Copies","args":1},"count":{"Exactly":{"kind":"Constant","args":1}},"group":null,"terms":{"cast_filter":null,"condition":null,"cost":"Free","during":null,"effects":[],"face_down":null,"flash":false,"into_exile":false,"limit":null,"may_look":false,"spend_as":null,"then":null}}}}}]},"player":{"kind":"AbilityController"}}}]},"optional":true,"player":{"kind":"AbilityController"}}}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":2},"otherwise":{"instructions":[]},"then":{"instructions":[{"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"Keyword","args":{"action":{"Convert":{"object":{"kind":"Source"}}},"actor":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]}}}
        ]}
    }}"#).unwrap()
}

fn offers(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::OfferPlays,
                ..
            }
        )
    })
}

/// "Copy it. You may cast the copy. If you do, convert" is the general offer
/// of copies, and a cast is counted by the copies on the stack.
#[test]
fn a_copy_cast_is_the_general_offer_and_counts_the_copies_on_the_stack() {
    let value = copy_ability();
    let ability: ir::Ability = serde_json::from_value(value.clone()).unwrap();
    let node = frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let NodeAbility::Triggered(trigger) = node else {
        panic!("trigger")
    };
    let program = &trigger.body.program;
    assert!(offers(&program.operations));
    assert_eq!(
        program
            .operations
            .iter()
            .filter(|operation| matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::StackCopiesOfCards,
                    ..
                }
            ))
            .count(),
        2
    );
    assert!(
        program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == ValueType::Target)
    );
    assert_eq!(
        trigger.body.targets[0].predicate,
        crate::TargetSpecPredicate::CapturedCombatDamageGraveyardSpell
    );
    // Copies that the offer does not name have no cast.
    let mut changed = value.clone();
    *changed
        .pointer_mut("/args/body/instructions/2/args/operation/args/cost/parts/0/PlayerAction/body/instructions/0/args/operation/args/cards/args")
        .unwrap() = serde_json::json!(9);
    let ability: ir::Ability = serde_json::from_value(changed).unwrap();
    assert!(frame::lower_ability(&mut Lowering::default(), &ability).is_err());
}

#[test]
fn soundwave_normal_node_catalog_has_copy_and_parity_programs() {
    let fixture = include_str!("../../../../fixtures/cards/sets/BOT/candidates.jsonl");
    let row = fixture
        .lines()
        .find(|line| line.contains("cc18e782-a965-404f-96f1-348f3ed799fd"))
        .unwrap();
    let source: crate::CardSource = serde_json::from_str(row).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let copy = card
        .abilities
        .iter()
        .find(|ability| ability.face_index == 0 && offers(&ability.program.operations))
        .unwrap()
        .program
        .clone();
    for (odd, name, power) in [(true, "Ravage", 3), (false, "Laserbeak", 2)] {
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.face_index == 1
                    && ability.program == vizier_content_magic::convert_program::then_token()
                    && ability.spec.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observation_condition
                            == Some(crate::TriggerObservationCondition::SpellManaValueParity {
                                odd,
                            })
                    })
            })
            .unwrap();
        assert_eq!(ability.tokens.len(), 1);
        assert_eq!(ability.tokens[0].name, name);
        assert_eq!(
            (ability.tokens[0].power, ability.tokens[0].toughness),
            (power, power)
        );
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities.iter().any(|ability| {
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&copy)
    }));
}
