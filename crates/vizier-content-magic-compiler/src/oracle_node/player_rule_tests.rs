use super::tests::probe_source;

#[test]
fn life_for_mana_permission_uses_normal_node_path() {
    use vizier_rules::{ActionKind, Capability, DurationKind, Operation};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source(
        "Sorcery",
        "Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.spec.targets.is_empty());
    assert!(
        ability
            .program
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::CreateLifePaidManaPermission
            ))
    );
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::CreateLifePaidManaPermission, inputs, .. } if inputs.len() == 5)));
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: DurationKind::UntilEndOfTurn,
            ..
        }
    )));
    assert_eq!(ability.program.parameters.len(), 1);
    assert!(ability.spec.effects.is_empty());
}

#[test]
fn life_for_mana_permission_refuses_unbound_operands() {
    use super::bindings::{Resolution, Scope};
    use oracle_ir_grammar::model::ir;
    let base = serde_json::json!({"kind":"CreateContinuousEffect", "args":{
        "source":{"kind":"Source"},
        "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
        "changes":[{"kind":"PlayerRule","args":{"LifeForManaAction":{
            "life":{"kind":"Constant","args":1},
            "mana":{"kind":"Vocabulary","args":{"family":"ManaProduceSymbol","form":"ManaProduceC"}}
        }}}], "duration":"EndOfTurn", "evaluation":"LiveObjects"
    }});
    let lower = |json: serde_json::Value, resolution| {
        let operation: ir::Operation = serde_json::from_value(json).unwrap();
        let mut scope = Scope {
            resolution,
            ..Scope::default()
        };
        super::operation::lower_operation(
            &mut super::context::Lowering::default(),
            &mut scope,
            &operation,
        )
        .is_ok()
    };
    assert!(lower(base.clone(), Resolution::Spell));
    assert!(!lower(base.clone(), Resolution::Triggered));
    for (pointer, value) in [
        (
            "/args/changes/0/args/LifeForManaAction/life/args",
            serde_json::json!(0),
        ),
        (
            "/args/changes/0/args/LifeForManaAction/mana/args/form",
            serde_json::json!("ManaProduceU"),
        ),
        ("/args/duration", serde_json::json!("EndOfCombat")),
        ("/args/affected/Players", serde_json::json!({"kind":"All"})),
        ("/args/evaluation", serde_json::json!("Snapshot")),
    ] {
        let mut changed = base.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        assert!(!lower(changed, Resolution::Spell), "{pointer}");
    }
}
