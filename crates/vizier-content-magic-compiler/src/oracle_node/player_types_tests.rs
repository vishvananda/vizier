//! The choice is a loop. The effect after it is one joint instruction.
use super::{CompilePath, context::Lowering, frame, tests::probe_source};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, DecisionKind, GATHERED_CREATURE_TYPES_CAPTURE as TYPES, Operation, Program,
    SelectorKind, ValueType, choice_prefix,
};

fn compile(text: &str) -> Program {
    let source = probe_source("Sorcery", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    let program = card.abilities[0].program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    for name in ["Whale", "Wurm"] {
        assert!(catalog.registries.subtypes.id_for(name).is_some());
    }
    assert_eq!(choice_prefix::staged_gap(&program), None);
    let wait = choice_prefix::waiting_positions(&program)
        .unwrap()
        .remove(0);
    assert!(wait.in_loop());
    let staged = choice_prefix::staged_choice(&program, &wait).unwrap();
    assert!(staged.kept_captures.contains(&TYPES));
    let mut loops = program.operations.iter().filter_map(|op| {
        if let Operation::ForEach {
            collection,
            item,
            operations,
            ..
        } = op
        {
            Some((collection, item, operations))
        } else {
            None
        }
    });
    let (collection, item, operations) = loops.next().unwrap();
    assert!(loops.next().is_none());
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::Select { out, selector: SelectorKind::PlayersInTurnOrder, .. }
            if out == collection)));
    assert!(matches!(operations.as_slice(), [
        Operation::Choose { kind: DecisionKind::CreatureType, player, out, maximum: 1, .. },
        Operation::Capture { capture_tag: TYPES, value }
    ] if player == item && value == out && value.value_type == ValueType::Subtype));
    let input = program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::LoadCapture {
                capture_tag: TYPES,
                out,
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::SelectMatching { inputs, .. } if inputs.contains(&input))));
    program
}

#[test]
fn destroy_after_all_answers_preserves_no_regeneration() {
    let program = compile(
        "Each player chooses a creature type. Destroy all creatures that aren't of a type chosen this way. They can't be regenerated.",
    );
    let mut destroy = program.operations.iter().filter_map(|op| {
        if let Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs,
            ..
        } = op
        {
            Some(inputs[1])
        } else {
            None
        }
    });
    let allowed = destroy.next().unwrap();
    assert!(destroy.next().is_none());
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstBool { out, value: false } if *out == allowed)));
}

#[test]
fn all_graveyards_share_one_filter_after_all_answers() {
    compile(
        "Each player chooses a creature type. Each player returns all creature cards of a type chosen this way from their graveyard to the battlefield.",
    );
}

#[test]
fn secret_random_restricted_and_foreign_choosers_are_not_public_visits() {
    let template = serde_json::json!({"kind":"Spell","args":{
        "announcement":{"targets":[],"modes":null},
        "body":{"instructions":[
            {"kind":"ForEachPlayer","args":{"players":{"kind":"All"},"binding":0,
             "starting_with":null,"in_chosen_direction":false,"body":{"instructions":[
                {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"ChooseValue","args":{
                    "choosers":{"kind":"One","args":{"kind":"Bound","args":0}},
                    "kind":"CreatureType","terms":{"count":{"Exactly":{"kind":"Constant","args":1}},
                    "except":[],"options":[],"ordered":false,"random":false,"secret":false,"unchosen":false}
                }}}}
             ]}}},
            {"kind":"Effect","args":{"result":4_294_967_294_u32,"operation":{"kind":"Destroy","args":{
                "objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},
                    "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
                        {"kind":"Not","args":{"kind":"Chosen","args":"CreatureType"}}]}}},
                "regeneration":false
            }}}}
        ]}
    }});
    let lower = |value| {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        frame::lower_ability(&mut Lowering::default(), &ability).is_ok()
    };
    assert!(lower(template.clone()));
    for field in [
        "secret", "random", "ordered", "unchosen", "binding", "count",
    ] {
        let mut edited = template.clone();
        let args = &mut edited["args"]["body"]["instructions"][0]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"];
        match field {
            "binding" => args["choosers"]["args"]["args"] = 1.into(),
            "count" => args["terms"]["count"]["Exactly"]["args"] = 2.into(),
            flag => args["terms"][flag] = true.into(),
        }
        assert!(!lower(edited), "{field}");
    }
}

#[test]
fn a_type_history_requires_a_typed_choice_capture() {
    let mut program = compile(
        "Each player chooses a creature type. Destroy all creatures that aren't of a type chosen this way. They can't be regenerated.",
    );
    let index = program
        .captures
        .iter()
        .position(|capture| capture.tag == TYPES)
        .unwrap();
    program.captures[index].kind = vizier_rules::CaptureKind::ControllerAtCreation;
    assert!(vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).is_err());
    program.captures[index].kind = vizier_rules::CaptureKind::ChosenValue;
    program.captures[index].value_type = ValueType::ObjectSet;
    assert!(vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).is_err());
}
