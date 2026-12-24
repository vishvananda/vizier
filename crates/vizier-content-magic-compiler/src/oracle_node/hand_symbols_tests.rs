use super::CompilePath;
use super::bindings::{Resolution, Scope};
use super::context::Lowering;
use oracle_ir_grammar::model::ir;

fn body() -> ir::Program {
    serde_json::from_value(serde_json::json!({"instructions":[
        {"kind":"Effect","args":{"result":0,"operation":{"kind":"ChooseObjects","args":{"player":{"kind":"AbilityController"},"objects":{"kind":"Zone","args":{"kind":"Card","scope":{"Players":{"zone":"Hand","players":{"kind":"One","args":{"kind":"AbilityController"}}}},"filter":{"kind":"Any"}}},"count":"AnyNumber","constraints":[]}}}},
        {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Reveal","args":{"objects":{"kind":"Selected","args":0}}}}},
        {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Multiply","args":[{"kind":"Constant","args":2},{"kind":"CountManaSymbols","args":{"objects":{"kind":"Selected","args":0},"colors":["Green"]}}]}}}}}
    ]})).unwrap()
}

#[test]
fn selected_hand_symbols_require_the_same_revealed_selection() {
    let compile = |body: &ir::Program| {
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        super::body::lower_program(&mut Lowering::default(), &mut scope, body)?;
        Ok::<_, super::context::Refused>((
            scope.emitter.finish(vizier_rules::ProgramKind::Resolution),
            scope.object_choice,
        ))
    };
    let (program, choice) = compile(&body()).unwrap();
    assert_eq!(
        vizier_content_magic::chroma_reveal::decode(&program),
        Some((crate::ManaColor::Green, 2))
    );
    let choice = choice.unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS, true)
    );
    let mut wrong = body();
    if let ir::Instruction::Effect {
        operation: ir::Operation::Reveal { objects },
        ..
    } = &mut wrong.instructions[1]
    {
        *objects = ir::ObjectSet::Selected(ir::ResultId(1));
    } else {
        panic!("reveal");
    }
    assert!(compile(&wrong).is_err());
    let mut missing = body();
    missing.instructions.pop();
    assert!(compile(&missing).is_err());
    let mut wrong_consumer = body();
    if let ir::Instruction::Effect {
        operation: ir::Operation::GainLife { amount, .. },
        ..
    } = &mut wrong_consumer.instructions[2]
        && let ir::Expr::Multiply(_, right) = amount
        && let ir::Expr::CountManaSymbols { objects, .. } = right.as_mut()
    {
        **objects = ir::ObjectSet::Selected(ir::ResultId(1));
    } else {
        panic!("symbol count");
    }
    assert!(compile(&wrong_consumer).is_err());
}

#[test]
fn phosphorescent_feast_uses_node_program_and_valid_catalog() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"e728a67f-764c-4d4a-81a2-7580ef9d6244", "name":"Phosphorescent Feast",
        "layout":"normal", "mana_cost":"{2}{G}{G}{G}", "type_line":"Sorcery",
        "oracle_text":"Chroma — Reveal any number of cards in your hand. You gain 2 life for each green mana symbol in those cards' mana costs."
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        vizier_content_magic::chroma_reveal::decode(&ability.program),
        Some((crate::ManaColor::Green, 2))
    );
    let choice = ability.spec.resolution_object_choice.as_ref().unwrap();
    assert_eq!(
        (choice.minimum, choice.maximum, choice.reveal),
        (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS, true)
    );
    assert_eq!(
        choice.source_player,
        crate::TriggerPlayer::AbilityController
    );
    assert_eq!(choice.chooser, crate::TriggerPlayer::AbilityController);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// A choice of hand cards that no reveal follows is an ordinary choice, so
/// "discard any number of cards" consumes it.
#[test]
fn a_hand_choice_without_a_reveal_is_an_ordinary_choice() {
    let mut body = body();
    body.instructions.truncate(1);
    let mut scope = Scope {
        resolution: Resolution::Spell,
        ..Scope::default()
    };
    super::body::lower_program(&mut Lowering::default(), &mut scope, &body).unwrap();
    assert!(scope.hand_symbols.is_none());
    assert!(scope.selections.contains_key(&0));
}
