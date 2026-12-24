use super::*;
use crate::oracle_node::{CompilePath, frame::NodeAbility};
use vizier_rules::CaptureKind;

fn instructions() -> ir::Program {
    serde_json::from_value(serde_json::json!({"instructions": [
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"Search","args":{
            "searcher":{"kind":"AbilityController"},"library_owner":{"kind":"AbilityController"},
            "top":null,"choices":[{"constraints":[],"count":{"UpTo":{"kind":"Constant","args":1}},
                "filter":{"kind":"AllOf","args":[{"kind":"Subtype","args":"Mercenary"},
                    {"kind":"AnyOf","args":[{"kind":"CardType","args":"Artifact"},{"kind":"CardType","args":"Battle"},{"kind":"CardType","args":"Creature"},{"kind":"CardType","args":"Enchantment"},{"kind":"CardType","args":"Land"},{"kind":"CardType","args":"Planeswalker"}]},
                    {"kind":"Property","args":{"property":"ManaValue","test":{"kind":"Compare","args":{"comparison":"LessOrEqual","value":{"kind":"Constant","args":2}}}}}]} }],
            "also":[],"either":false,"outside":false}}}},
        {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{
            "objects":{"kind":"Selected","args":0},"destination":{"Battlefield":{"controller":{"Player":{"kind":"AbilityController"}},"arrival":{"controller":null,"counters":[],"states":[],"tapped":false}}},"qualifiers":[]}}}},
        {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"Shuffle","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"excluding":null}}}}
    ]})).unwrap()
}

#[test]
fn library_payment_accepts_owned_single_choice_and_keeps_program_metadata() {
    let text = "{T}: Search your library for a Mercenary permanent card with mana value 2 or less, put it onto the battlefield, then shuffle.";
    let audit = crate::oracle_node::tests::audit("Creature — Human", text);
    let Some(NodeAbility::Activated(mut node)) = audit[0].lowered.clone() else {
        panic!("search did not lower: {audit:?}")
    };
    node.activation
        .additional_costs
        .push(crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard,
        ));
    assert!(eligible(&node.activation, &node.body, &instructions()));
    let choice = node.body.object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, 1, true)
    );
    assert!(
        matches!(&choice.predicate, crate::TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { zone: crate::AbilityZone::Library, maximum_mana_value: 2, required_subtypes, .. } if required_subtypes == &["Mercenary"])
    );
    let source = crate::oracle_node::tests::probe_source("Creature — Human", text);
    let reader = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, compiled) = reader.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let compiled = compiled.unwrap();
    assert_eq!(
        compiled.abilities[0].spec.resolution_object_choice.as_ref(),
        Some(choice.as_ref())
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn library_payment_refuses_changed_operands_and_capture_contracts() {
    let text = "{T}: Search your library for a Mercenary permanent card with mana value 2 or less, put it onto the battlefield, then shuffle.";
    let audit = crate::oracle_node::tests::audit("Creature — Human", text);
    let Some(NodeAbility::Activated(mut node)) = audit[0].lowered.clone() else {
        panic!("search did not lower")
    };
    node.activation
        .additional_costs
        .push(crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardChosenCard,
        ));
    let mut source = instructions();
    if let ir::Instruction::Effect {
        operation: ir::Operation::Search { choices, .. },
        ..
    } = &mut source.instructions[0]
    {
        choices[0].count = ir::Count::UpTo(ir::Expr::Constant(2));
    } else {
        panic!("search expected")
    }
    assert!(!eligible(&node.activation, &node.body, &source));
    let mut source = instructions();
    if let ir::Instruction::Effect {
        operation: ir::Operation::Move { objects, .. },
        ..
    } = &mut source.instructions[1]
    {
        *objects = ir::ObjectSet::Selected(ir::ResultId(7));
    } else {
        panic!("move expected")
    }
    assert!(!eligible(&node.activation, &node.body, &source));
    node.body.program.captures.push(vizier_rules::CaptureSpec {
        tag: 12,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Object,
    });
    assert!(!eligible(&node.activation, &node.body, &instructions()));
}

#[test]
fn an_instruction_search_follows_any_object_cost() {
    for text in [
        "{U}, Discard an artifact card: Search your library for an artifact card with mana value 1 or less, reveal it, put it into your hand, then shuffle.",
        "{2}, {T}, Sacrifice a black creature, a red creature, and a green creature: Search your library for a card named Hellkite Overlord, put it onto the battlefield, then shuffle.",
        "Pay 2 life, Sacrifice another creature: Search your library for a card, put that card into your hand, then shuffle.",
        "{T}, Sacrifice three artifacts: Search your library for an artifact card, put it onto the battlefield, then shuffle.",
    ] {
        let source = crate::oracle_node::tests::probe_source("Enchantment Creature — Human", text);
        let reader = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (_, compiled) = reader.compile_with_path(&source, &rules);
        assert!(compiled.is_ok(), "{text}: {compiled:?}");
    }
}
