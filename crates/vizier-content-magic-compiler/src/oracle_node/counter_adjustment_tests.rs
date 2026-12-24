use super::CompilePath;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Register, ValueType};

#[test]
fn each_counter_kind_compiles_with_target_and_controller_metadata() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "When this creature enters, for each kind of counter on target permanent, put another counter of that kind on it or remove one from it.";
    for (id, name, cost, kind, power, toughness) in [
        (
            "e3473ed5-f2b2-4a41-aed9-ee37caa9d7be",
            "Dramatist's Puppet",
            "{4}",
            "Artifact Creature — Construct",
            "2",
            "2",
        ),
        (
            "a55bdb73-e17a-414d-b27f-dc53af2f345c",
            "Quarry Hauler",
            "{3}{G}",
            "Creature — Camel",
            "4",
            "3",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":id, "name":name, "layout":"normal", "mana_cost":cost,
            "type_line":kind, "power":power, "toughness":toughness,
            "oracle_text":text, "keywords":[]
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let card = result.unwrap();
        assert_eq!(
            card.abilities[0].program,
            vizier_content_magic::counter_adjustment::program()
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

fn operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({
        "kind":"EachCounterKind", "args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "among":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
            "optional":false,
            "options":[{"PutThatKind":{"kind":"Target","args":{"slot":0,"index":0}}},
                       {"RemoveThatKind":{"kind":"Target","args":{"slot":0,"index":0}}}]
        }
    }))
    .unwrap()
}

fn scope() -> super::bindings::Scope {
    let mut scope = super::bindings::Scope {
        resolution: super::bindings::Resolution::Triggered,
        ..Default::default()
    };
    let target = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, target, true);
    scope
}

#[test]
fn each_counter_kind_refuses_unproved_operands_and_continuations() {
    let op = operation();
    let refused = |scope: &mut super::bindings::Scope, op: &ir::Operation| {
        super::operation::lower_operation(&mut super::context::Lowering::default(), scope, op)
            .is_err()
    };
    let mut optional = op.clone();
    if let ir::Operation::EachCounterKind { optional, .. } = &mut optional {
        *optional = true;
    }
    assert!(refused(&mut scope(), &optional));
    let mut different = op.clone();
    if let ir::Operation::EachCounterKind { options, .. } = &mut different {
        options[1] = ir::CounterStep::RemoveThatKind(ir::ObjectRef::Source);
    }
    assert!(refused(&mut scope(), &different));
    let mut missing = op.clone();
    if let ir::Operation::EachCounterKind { options, .. } = &mut missing {
        options.pop();
    }
    assert!(refused(&mut scope(), &missing));
    let mut other_actor = op.clone();
    if let ir::Operation::EachCounterKind { actor, .. } = &mut other_actor {
        *actor = ir::PlayerSet::One(ir::PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        });
    }
    assert!(refused(&mut scope(), &other_actor));
    let mut wrong_target = scope();
    wrong_target
        .bindings
        .bind_target(0, 0, Register::new(0, ValueType::Target), false);
    assert!(refused(&mut wrong_target, &op));
    let mut spell = scope();
    spell.resolution = super::bindings::Resolution::Spell;
    assert!(refused(&mut spell, &op));
    let mut nested = scope();
    nested.extent = super::bindings::Extent::Step;
    assert!(refused(&mut nested, &op));
}
