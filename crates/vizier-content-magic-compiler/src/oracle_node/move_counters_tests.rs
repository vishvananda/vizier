use super::CompilePath;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, Register, ValueType};

#[test]
fn chosen_counter_move_emits_the_program_and_renders() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, mana, type_line, power, toughness, text) in [
        (
            "d27bb97d-286b-4947-8d7b-443e4df93319",
            "Nesting Grounds",
            None,
            "Land",
            None,
            None,
            "{T}: Add {C}.\n{1}, {T}: Move a counter from target permanent you control onto a second target permanent. Activate only as a sorcery.",
        ),
        (
            "3f03d0e6-c7c0-484c-bb65-b8cbf0bd802b",
            "Leech Bonder",
            Some("{2}{U}"),
            "Creature — Merfolk Soldier",
            Some("3"),
            Some("3"),
            "This creature enters with two -1/-1 counters on it.\n{U}, {Q}: Move a counter from target creature onto a second target creature. ({Q} is the untap symbol.)",
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":id, "name":name, "layout":"normal", "mana_cost":mana,
            "type_line":type_line, "power":power, "toughness":toughness,
            "oracle_text":text, "keywords":[]
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let node = result.unwrap();
        node.abilities
            .iter()
            .find(|ability| ability.program == vizier_content_magic::move_chosen_counter_program())
            .expect("counter move program");
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
    }
}

fn move_operation() -> ir::Operation {
    serde_json::from_value(serde_json::json!({"kind":"MoveCounters", "args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "from":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
        "to":{"kind":"One","args":{"kind":"Target","args":{"slot":1,"index":0}}},
        "kind":null,"amount":"One"
    }}))
    .unwrap()
}

fn scope() -> super::bindings::Scope {
    let mut scope = super::bindings::Scope {
        resolution: super::bindings::Resolution::Activated,
        ..Default::default()
    };
    for slot in 0..2 {
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(slot, 0, target, true);
        scope.emitter.require(Capability::TargetValidation);
        scope.emitter.push(Operation::ValidateTarget {
            target,
            target_spec: u32::from(slot) + 1,
        });
    }
    scope.emitter.begin_body();
    scope
}

#[test]
fn chosen_counter_move_refuses_unsupported_operands_and_frames() {
    let original = move_operation();
    let mut reversed = original.clone();
    if let ir::Operation::MoveCounters { from, to, .. } = &mut reversed {
        std::mem::swap(from, to);
    }
    let mut other_actor = original.clone();
    if let ir::Operation::MoveCounters { actor, .. } = &mut other_actor {
        *actor = ir::PlayerSet::All;
    }
    for operation in [reversed, other_actor] {
        assert!(
            super::operation::lower_operation(
                &mut super::context::Lowering::default(),
                &mut scope(),
                &operation
            )
            .is_err()
        );
    }
    let mut wrong_frame = scope();
    wrong_frame.resolution = super::bindings::Resolution::Triggered;
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut wrong_frame,
            &original
        )
        .is_err()
    );
    let mut extra = scope();
    extra.emitter.push(Operation::ConstInt {
        out: Register::new(2, ValueType::Int),
        value: 1,
    });
    assert!(
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut extra,
            &original
        )
        .is_err()
    );
}

#[test]
fn distinct_target_requires_an_earlier_singleton_permanent() {
    let target = |slot, filter: serde_json::Value| {
        serde_json::json!({
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":filter,
            "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
            "players":null,"slot":slot
        })
    };
    let excluded = |slot, index| {
        serde_json::json!({"kind":"Not","args":{
            "kind":"SameObject","args":{"kind":"Target","args":{"slot":slot,"index":index}}
        }})
    };
    let first = target(0, serde_json::json!({"kind":"CardType","args":"Creature"}));
    let announcement = |second| -> ir::Announcement {
        serde_json::from_value(serde_json::json!({"modes":null,"targets":[first.clone(),second]}))
            .unwrap()
    };
    let valid = announcement(target(1, excluded(0, 0)));
    let result = super::targets::lower_announcement(
        &mut super::context::Lowering::default(),
        &mut super::bindings::Scope::default(),
        &valid,
        false,
    )
    .unwrap();
    let other = vizier_content_magic::TargetRelation::OtherThanTargets { target_group: 1 };
    assert!(matches!(
        &result[1].predicate,
        crate::TargetSpecPredicate::Related { relation, inner }
            if *relation == other && **inner == crate::TargetSpecPredicate::Permanent
    ));
    for second in [target(1, excluded(1, 0)), target(1, excluded(0, 1))] {
        assert!(
            super::targets::lower_announcement(
                &mut super::context::Lowering::default(),
                &mut super::bindings::Scope::default(),
                &announcement(second),
                false
            )
            .is_err()
        );
    }
}

#[test]
fn distinct_target_accepts_a_filtered_permanent() {
    let card:crate::CardSource = serde_json::from_value(serde_json::json!({"oracle_id": "ef4b0ced-70a1-41d8-9aed-34e75f979c5f", "name": "Pit Fight", "layout": "normal", "mana_cost": "{1}{R/G}", "type_line": "Instant", "oracle_text": "Target creature you control fights another target creature. (Each deals damage equal to its power to the other.)", "keywords": ["Fight"]})).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    let card = result.unwrap();
    assert_eq!(path, crate::oracle_node::CompilePath::Node);
    let other = vizier_content_magic::TargetRelation::OtherThanTargets { target_group: 1 };
    assert!(matches!(
        &card.abilities[0].spec.targets[1].predicate,
        crate::TargetSpecPredicate::Related { relation, inner }
            if *relation == other
                && matches!(**inner, crate::TargetSpecPredicate::PermanentTypes(_))
    ));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
