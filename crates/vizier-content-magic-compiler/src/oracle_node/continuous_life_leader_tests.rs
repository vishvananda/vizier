use super::*;
use crate::oracle_node::CompilePath;

#[test]
fn unique_life_leader_node_program_and_metadata() {
    let card: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000000201",
        "name":"First Nomad", "layout":"normal", "mana_cost":"{G}",
        "type_line":"Creature — Ogre", "power":"2", "toughness":"2", "colors":["G"],
        "oracle_text":"At the beginning of your upkeep, if a player has more life than each other player, the player with the most life gains control of this creature."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let result_card = result.unwrap();
    let ability = &result_card.abilities[0];
    assert!(ability.condition_program.as_ref().is_some_and(|program| {
        program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::Select {
                    selector: vizier_rules::SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                    ..
                }
            )
        })
    }));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ForEach { maximum: 1, operations, .. } if operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::CreateContinuousEffect, .. })))));
    assert_eq!(
        crate::decode_static_operation(&ability.continuous_programs[0]),
        Ok(crate::StaticOperation::SetCapturedController {
            target_capture: 0,
            controller_capture: 1
        })
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&result_card)).unwrap();
    let catalog = crate::build_catalog(vec![result_card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn unique_life_leader_winner_refuses_other_operands() {
    let mut json = serde_json::json!({"kind":"Extreme", "args":{
        "highest":true, "number":"Life", "players":{"kind":"All"}
    }});
    let mut scope = Scope::default();
    let mut lowering = Lowering::default();
    let player: ir::PlayerRef = serde_json::from_value(json.clone()).unwrap();
    assert!(
        super::super::players::unique_greatest_life(&mut lowering, &mut scope, &player).is_ok()
    );
    json["args"]["highest"] = serde_json::json!(false);
    let player: ir::PlayerRef = serde_json::from_value(json).unwrap();
    assert!(
        super::super::players::unique_greatest_life(&mut lowering, &mut scope, &player).is_err()
    );
}

#[test]
fn unique_life_leader_control_refuses_live_subject_and_short_duration() {
    let mut json = serde_json::json!({"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"},
        "affected":{"Objects":{"kind":"One","args":{"kind":"Source"}}},
        "changes":[{"kind":"SetController","args":{"kind":"Extreme","args":{
            "highest":true,"number":"Life","players":{"kind":"All"}}}}],
        "duration":"Indefinite", "evaluation":"Snapshot"
    }});
    for (field, value) in [("evaluation", "LiveObjects"), ("duration", "EndOfTurn")] {
        let mut changed = json.clone();
        changed["args"][field] = serde_json::json!(value);
        let operation: ir::Operation = serde_json::from_value(changed).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            bindings: super::super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        assert!(
            super::super::operation::lower_operation(
                &mut Lowering::default(),
                &mut scope,
                &operation
            )
            .is_err()
        );
    }
    json["args"]["source"] = serde_json::json!({"kind":"EventSubject"});
    let operation: ir::Operation = serde_json::from_value(json).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: super::super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        super::super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation)
            .is_err()
    );
}
