use crate::CardSource;

#[test]
fn opponent_chosen_creature_receives_chosen_source_damage() {
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"db121503-8a34-498a-829c-72c33798369b",
        "name":"Nova Pentacle", "layout":"normal", "mana_cost":"{4}",
        "type_line":"Artifact",
        "oracle_text":"{3}, {T}: The next time a source of your choice would deal damage to you this turn, that damage is dealt to target creature of an opponent's choice instead."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert!(matches!(ability.spec.targets.as_slice(), [target]
        if target.chooser == crate::TargetChooser::OpponentChosenByAbilityController
            && target.predicate == crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])));
    let actions: Vec<_> = ability
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ApplyAction { kind, .. } = operation {
                Some(*kind)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        actions,
        [
            ActionKind::ChooseDamageSource,
            ActionKind::CreateDamageEffect
        ]
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn opponent_chosen_redirection_refuses_changed_subscription() {
    use crate::oracle_node::{
        bindings::{ChosenDamageSource, Scope},
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, ChosenSourceFilterKind, Operation, ValueType};
    let base = serde_json::json!({"kind":"CreateReplacement","args":{
        "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},"source_kind":"Any","sources":{"kind":"SameObject","args":{"kind":"Result","args":{"result":7,"phase":"Before","index":0}}},"subject":"Recipient"}},
        "limit":"NextOccurrence","duration":"EndOfTurn","body":{"instructions":[{"kind":"Effect","args":{"result":8,"operation":{"kind":"ModifyEvent","args":{"change":{"RedirectDamage":{"amount":"All","recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}}}}}}}}]}
    }});
    for edit in 0..6 {
        let mut value = base.clone();
        if edit == 1 {
            value["args"]["event"]["Damage"]["sources"]["args"]["args"]["result"] = 9.into();
        }
        if edit == 2 {
            value["args"]["event"]["Damage"]["kind"] = "Combat".into();
        }
        if edit == 3 {
            value["args"]["limit"] = "UntilExpired".into();
        }
        if edit == 4 {
            value["args"]["duration"] = "Indefinite".into();
        }
        if edit == 5 {
            value["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["change"]["RedirectDamage"]
                ["recipients"]["args"]["args"]["args"]["slot"] = 1.into();
        }
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateReplacement {
            event,
            limit,
            duration,
            body,
        } = &operation
        else {
            panic!("replacement")
        };
        let mut scope = Scope {
            created_replacement_frame: Some(true),
            final_step: true,
            opponent_target_chooser: true,
            chosen_damage_source: Some(ChosenDamageSource::Filtered {
                result: 7,
                kind: ChosenSourceFilterKind::Any,
                mask: 0,
            }),
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.bindings.first_target_type = Some(crate::PermanentType::Creature);
        let result = super::replacement::create(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            event,
            limit,
            duration,
            body,
        );
        // Edit 2 moves combat damage only, and edit 3 moves each instance
        // until the turn ends. Each is a created damage effect that states
        // its kind and uses (rule 614.9), also the unchanged text.
        assert_eq!(result.is_ok(), matches!(edit, 0 | 2 | 3), "edit {edit}");
        if !matches!(edit, 0 | 2 | 3) {
            continue;
        }
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        let action = |wanted: ActionKind| {
            program.operations.iter().find_map(|operation| {
                if let Operation::ApplyAction { kind, inputs, .. } = operation
                    && *kind == wanted
                {
                    Some(inputs.clone())
                } else {
                    None
                }
            })
        };
        let constant = |wanted| {
            program.operations.iter().find_map(|operation| {
                if let Operation::ConstInt { out, value } = operation
                    && *out == wanted
                {
                    Some(*value)
                } else {
                    None
                }
            })
        };
        let flag = |wanted| {
            program.operations.iter().find_map(|operation| {
                if let Operation::ConstBool { out, value } = operation
                    && *out == wanted
                {
                    Some(*value)
                } else {
                    None
                }
            })
        };
        // The kind of damage and whether one time uses the effect up.
        let created = action(ActionKind::CreateDamageEffect)
            .map(|inputs| (constant(inputs[0]), flag(inputs[5])));
        let stated =
            |kind: vizier_rules::PreventedDamage, once: bool| (Some(kind.tag()), Some(once));
        let expected = match edit {
            2 => stated(vizier_rules::PreventedDamage::Combat, true),
            3 => stated(vizier_rules::PreventedDamage::All, false),
            _ => stated(vizier_rules::PreventedDamage::All, true),
        };
        assert_eq!(created, Some(expected), "edit {edit} {program:?}");
    }
}
