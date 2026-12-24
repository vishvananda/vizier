use super::*;
use crate::oracle_node::CompilePath;
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, ValueType};

const SOURCE: &str = r#"{"oracle_id":"a2310312-6e1e-4e34-a351-9aef499a810f","name":"Raging River","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"Whenever one or more creatures you control attack, each defending player divides all creatures without flying they control into a \"left\" pile and a \"right\" pile. Then, for each attacking creature you control, choose \"left\" or \"right.\" That creature can't be blocked this combat except by creatures with flying and creatures in a pile with the chosen label."}"#;
const BODY: &str = r#"{"instructions":[{"args":{"binding":0,"body":{"instructions":[{"args":{"operation":{"args":{"actor":{"args":{"args":0,"kind":"Bound"},"kind":"One"},"chooser":null,"count":null,"names":["Left","Right"],"objects":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"args":0,"kind":"Bound"},"kind":"One"},"kind":"ControlledBy"},{"args":{"args":{"kind":"Flying"},"kind":"HasKeyword"},"kind":"Not"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"}},"kind":"Piles"},"result":4294967295},"kind":"Effect"}]},"in_chosen_direction":false,"players":{"args":{"binding":0,"condition":{"args":{"player":{"args":0,"kind":"Bound"},"players":{"kind":"Scoped"}},"kind":"PlayerIn"}},"kind":"Matching"},"starting_with":null},"kind":"ForEachPlayer"},{"args":{"binding":0,"body":{"instructions":[{"args":{"operation":{"args":{"actor":{"args":{"kind":"AbilityController"},"kind":"One"},"from":null,"names":["Left","Right"],"object":{"args":0,"kind":"Bound"},"random":false,"then":null},"kind":"ChoosePile"},"result":4294967294},"kind":"Effect"},{"args":{"operation":{"args":{"affected":{"Objects":{"args":{"args":0,"kind":"Bound"},"kind":"One"}},"changes":[{"args":{"Prohibit":{"BeBlocked":{"args":{"args":[{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":0,"kind":"Bound"},"kind":"InPile"}],"kind":"AllOf"},{"args":[{"args":"Creature","kind":"CardType"},{"args":{"kind":"Flying"},"kind":"HasKeyword"}],"kind":"AllOf"}],"kind":"AnyOf"},"kind":"Not"}}},"kind":"Rule"}],"duration":"EndOfCombat","evaluation":"LiveObjects","source":{"kind":"Source"}},"kind":"CreateContinuousEffect"},"result":4294967293},"kind":"Effect"}]},"objects":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"},{"kind":"Attacking"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"}},"kind":"ForEachObject"}]}"#;

#[test]
fn raging_river_normal_node_program_and_catalog() {
    let source: crate::CardSource = serde_json::from_str(SOURCE).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let program = ability.program.clone();
    assert!(
        matches!(program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::PartitionDefendersAndRestrictBlocks, inputs, continuation_slot: Some(0), item_bound: MAXIMUM_BOUNDED_ITEMS }, Operation::Return] if inputs == &program.parameters && inputs.len() == 1 && inputs[0].value_type == ValueType::Player)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog.program(catalog.abilities[0].programs.resolution.unwrap()),
        Some(&program)
    );
}

#[test]
fn labeled_combat_partition_refuses_changed_operands() {
    let original: serde_json::Value = serde_json::from_str(BODY).unwrap();
    let program: ir::Program = serde_json::from_value(original.clone()).unwrap();
    let mut scope = Scope {
        controlled_attack_declaration: true,
        resolution: super::super::bindings::Resolution::Triggered,
        ..Scope::default()
    };
    lower_program(&mut Lowering::default(), &mut scope, &program).unwrap();
    let program = scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution);
    assert!(matches!(
        program.operations.as_slice(),
        [
            Operation::ApplyAction {
                kind: ActionKind::PartitionDefendersAndRestrictBlocks,
                ..
            },
            Operation::Return
        ]
    ));
    let mut cases = Vec::new();
    for (pointer, value) in [
        (
            "/instructions/0/args/body/instructions/0/args/operation/args/actor/args/args",
            serde_json::json!(7),
        ),
        (
            "/instructions/0/args/body/instructions/0/args/operation/args/objects/args/filter/args/2/args/args/kind",
            serde_json::json!("Haste"),
        ),
        (
            "/instructions/1/args/body/instructions/0/args/operation/args/random",
            serde_json::json!(true),
        ),
        (
            "/instructions/1/args/body/instructions/1/args/operation/args/duration",
            serde_json::json!("EndOfTurn"),
        ),
        (
            "/instructions/1/args/body/instructions/1/args/operation/args/affected/Objects/args/args",
            serde_json::json!(9),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        cases.push(changed);
    }
    for changed in cases {
        let program: ir::Program = serde_json::from_value(changed).unwrap();
        let mut scope = Scope {
            controlled_attack_declaration: true,
            resolution: super::super::bindings::Resolution::Triggered,
            ..Scope::default()
        };
        assert!(lower_program(&mut Lowering::default(), &mut scope, &program).is_err());
    }
}
