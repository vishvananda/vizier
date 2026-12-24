//! Fixed counters and transformed faces are part of the entry itself.
use super::bindings::{EventBinding, Resolution, Scope};
use super::context::Lowering;
use super::movement::lower_move;
use crate::oracle_node::CompilePath;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

fn arrival(
    controller: &serde_json::Value,
    tapped: bool,
    counters: &serde_json::Value,
    states: &serde_json::Value,
) -> ir::MovementDestination {
    serde_json::from_value(serde_json::json!({"Battlefield":{
        "controller": controller,
        "arrival":{"controller":null,"tapped":tapped,"states":states,"counters":counters}
    }}))
    .unwrap()
}

fn plus_one(count: i64) -> serde_json::Value {
    serde_json::json!([{"PowerToughness":[1,1]},{"kind":"Constant","args":count}])
}

/// Lower one move of a target; `captured` marks it as the graveyard successor.
fn lowered(
    destination: &ir::MovementDestination,
    captured: bool,
    batch: bool,
) -> Option<(vizier_rules::Program, Register)> {
    let mut scope = Scope::default();
    let target = scope.emitter.parameter(ValueType::Target);
    if captured {
        let owner = scope.emitter.parameter(ValueType::Player);
        scope.graveyard_successor = EventBinding::Read { target, owner };
    }
    lower_move(
        &mut Lowering::default(),
        &mut scope,
        target,
        destination,
        batch,
    )
    .ok()?;
    Some((scope.emitter.finish(ProgramKind::TriggerResolution), target))
}

#[test]
fn a_fixed_counter_arrival_of_any_target_is_one_relocation() {
    for controller in [
        serde_json::json!("Owner"),
        serde_json::json!({"Player":{"kind":"AbilityController"}}),
    ] {
        let destination = arrival(
            &controller,
            false,
            &serde_json::json!([plus_one(2)]),
            &serde_json::json!([]),
        );
        let (program, target) = lowered(&destination, false, false).unwrap();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction { kind: ActionKind::CounteredObjectRelocation, inputs, .. }
                if inputs.first() == Some(&target)
        )));
        assert!(
            !program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::ProposeEvent { .. }))
        );
        assert!(lowered(&destination, false, true).is_none());
    }
}

#[test]
fn unsupported_counter_arrivals_are_refused() {
    let controller = serde_json::json!({"Player":{"kind":"AbilityController"}});
    let none = serde_json::json!([]);
    for (tapped, counters, states) in [
        // Two kinds, an X count, a counter with a rule that does not run, and
        // states with no entry operand.
        (
            false,
            serde_json::json!([plus_one(1), plus_one(1)]),
            none.clone(),
        ),
        (
            false,
            serde_json::json!([[{"PowerToughness":[1,1]},{"kind":"AnnouncedX"}]]),
            none.clone(),
        ),
        (
            false,
            serde_json::json!([[{"Named":"DecayedCounter"},{"kind":"Constant","args":1}]]),
            none.clone(),
        ),
        (
            false,
            serde_json::json!([plus_one(1)]),
            serde_json::json!(["Transformed"]),
        ),
        (false, none.clone(), serde_json::json!(["FaceDown"])),
    ] {
        let destination = arrival(&controller, tapped, &counters, &states);
        assert!(lowered(&destination, false, false).is_none());
    }
}

#[test]
fn only_a_captured_graveyard_card_returns_transformed_by_itself() {
    let none = serde_json::json!([]);
    for tapped in [false, true] {
        let destination = arrival(
            &serde_json::json!("Owner"),
            tapped,
            &none,
            &serde_json::json!(["Transformed"]),
        );
        let (program, target) = lowered(&destination, true, false).unwrap();
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction { kind: ActionKind::ReturnCardTransformed, inputs, .. }
                if inputs.first() == Some(&target)
        )));
        assert!(program.operations.iter().any(
            |operation| matches!(operation, Operation::ConstBool { value, .. } if *value == tapped)
        ));
        assert!(lowered(&destination, false, false).is_none());
        assert!(lowered(&destination, true, true).is_none());
    }
}

#[test]
fn an_activated_exile_and_return_keeps_the_stated_controller() {
    let exile = ir::Instruction::Effect {
        result: ir::ResultId(5),
        operation: ir::Operation::Move {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            destination: ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival: ir::ExileArrival::default(),
            },
            qualifiers: Vec::new(),
        },
    };
    for (controller, procedure) in [
        (
            ir::EntryController::Owner,
            vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformedUnderOwner,
        ),
        (
            ir::EntryController::Player(ir::PlayerRef::AbilityController),
            vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformed,
        ),
    ] {
        let enter = ir::Instruction::Effect {
            result: ir::ResultId(6),
            operation: ir::Operation::Move {
                objects: ir::ObjectSet::InZone {
                    objects: Box::new(ir::ObjectSet::Transition {
                        result: ir::ResultId(5),
                        phase: ir::ObjectPhase::After,
                    }),
                    zone: ir::EventZone::Exile,
                },
                destination: ir::MovementDestination::Battlefield {
                    controller,
                    arrival: ir::BattlefieldArrival {
                        states: vec![ir::BattlefieldState::Transformed],
                        ..ir::BattlefieldArrival::default()
                    },
                },
                qualifiers: Vec::new(),
            },
        };
        let mut scope = Scope {
            bindings: super::bindings::Bindings::with_source(),
            resolution: Resolution::Activated,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::body::lower_program(
            &mut Lowering::default(),
            &mut scope,
            &ir::Program {
                instructions: vec![exile.clone(), enter],
            },
        )
        .unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ConstInt { value, .. } if *value == i64::from(procedure.tag())
        )));
    }
}

#[test]
fn printed_counter_returns_compile_and_near_misses_do_not() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (name, text, admitted) in [
        (
            "Evil Reawakened",
            "Return target creature card from your graveyard to the battlefield with two additional +1/+1 counters on it.",
            true,
        ),
        (
            "Unbreakable Bond",
            "Return target creature card from your graveyard to the battlefield with a lifelink counter on it.",
            true,
        ),
        (
            "Rite of the Moth",
            "Return target creature card from your graveyard to the battlefield with a finality counter on it.",
            true,
        ),
        (
            "Perennation",
            "Return target permanent card from your graveyard to the battlefield with a hexproof counter and an indestructible counter on it.",
            false,
        ),
    ] {
        let source = serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a221", "name":name, "layout":"normal", "mana_cost":"{4}{B}", "type_line":"Sorcery", "oracle_text":text})).unwrap();
        let (path, compiled) = grammar.compile_with_path(&source, &ruleset);
        if !admitted {
            assert!(compiled.is_err(), "{name}");
            continue;
        }
        assert_eq!(path, CompilePath::Node, "{name}");
        let compiled = compiled.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
