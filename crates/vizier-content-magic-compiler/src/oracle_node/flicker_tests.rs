//! Direct exile receipts retain their exact post-replacement arrivals.
use crate::oracle_node::CompilePath;

#[test]
fn printed_flicker_keeps_owner_and_controller_destinations() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (name, text) in [
        (
            "Flicker of Fate",
            "Exile target creature or enchantment, then return it to the battlefield under its owner's control.",
        ),
        (
            "Cloudshift",
            "Exile target creature you control, then return that card to the battlefield under your control.",
        ),
        (
            "Displace",
            "Exile up to two target creatures you control, then return those cards to the battlefield under their owner's control.",
        ),
        (
            "Blur",
            "Exile target creature you control, then return that card to the battlefield under its owner's control.\nDraw a card.",
        ),
    ] {
        let source = serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000ca31", "name":name, "layout":"normal", "mana_cost":"{W}", "type_line":"Instant", "oracle_text":text})).unwrap();
        let (path, compiled) = grammar.compile_with_path(&source, &ruleset);
        assert_eq!(path, CompilePath::Node, "{name}");
        let compiled = compiled.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn transition_and_zone_sets_require_the_right_bound_result() {
    use super::{
        bindings::Scope,
        context::Lowering,
        objects::{self, Objects},
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::ValueType;
    let after = ir::ObjectSet::Transition {
        result: ir::ResultId(7),
        phase: ir::ObjectPhase::After,
    };
    let before = ir::ObjectSet::Transition {
        result: ir::ResultId(7),
        phase: ir::ObjectPhase::Before,
    };
    let in_exile = ir::ObjectSet::InZone {
        objects: Box::new(after.clone()),
        zone: ir::EventZone::Exile,
    };
    let in_hand = ir::ObjectSet::InZone {
        objects: Box::new(after.clone()),
        zone: ir::EventZone::Hand,
    };
    let mut scope = Scope::default();
    assert!(objects::lower_objects(&mut Lowering::default(), &mut scope, &after).is_err());
    let arrivals = scope.emitter.parameter(ValueType::ObjectSet);
    scope.transitions_after.insert(7, (arrivals, 5));
    assert!(
        matches!(objects::lower_objects(&mut Lowering::default(), &mut scope, &after), Ok(Objects::Set(found, 5)) if found == arrivals)
    );
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &in_exile),
        Ok(Objects::Set(_, 5))
    ));
    assert!(objects::lower_objects(&mut Lowering::default(), &mut scope, &before).is_err());
    assert!(objects::lower_objects(&mut Lowering::default(), &mut scope, &in_hand).is_err());
}

#[test]
fn unused_move_stays_ordinary_and_repeated_reads_bind_once() {
    use super::{
        bindings::Scope,
        context::Lowering,
        objects::{self, Objects},
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{Capability, Operation, ProgramKind, ProposalKind, ValueType};
    for read in [false, true] {
        let mut scope = Scope::default();
        let target = scope.emitter.parameter(ValueType::Target);
        let region = scope.emitter.parameter(ValueType::Region);
        let controller = scope.emitter.parameter(ValueType::Player);
        scope.emitter.require(Capability::ZoneMoveProposal);
        scope.emitter.begin_body();
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, region, controller],
        });
        assert!(scope.emitter.remember_move(7));
        scope.transition_producers.insert(7);
        let intervening = scope.emitter.constant(5);
        let after = ir::ObjectSet::Transition {
            result: ir::ResultId(7),
            phase: ir::ObjectPhase::After,
        };
        if read {
            let first =
                objects::lower_objects(&mut Lowering::default(), &mut scope, &after).unwrap();
            let second =
                objects::lower_objects(&mut Lowering::default(), &mut scope, &after).unwrap();
            assert!(matches!((first, second), (Objects::Set(a, _), Objects::Set(b, _)) if a == b));
        }
        let program = scope.emitter.finish(ProgramKind::Resolution);
        if read {
            assert_eq!(program.captures.len(), 1);
            assert!(
                matches!(&program.operations[..], [Operation::Query { .. }, Operation::AsObjectSet { .. }, Operation::ConstBool { .. }, Operation::ProposeEventWithResult { .. }, Operation::LoadCapture { .. }, Operation::ConstInt { out, .. }, Operation::Return] if *out == intervening)
            );
        } else {
            assert!(program.captures.is_empty());
            assert!(
                matches!(&program.operations[..], [Operation::ProposeEvent { .. }, Operation::ConstInt { out, .. }, Operation::Return] if *out == intervening)
            );
        }
        vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    }
}

#[test]
fn transformed_return_needs_the_live_exile_receipt() {
    use super::{
        bindings::{Bindings, Resolution, Scope},
        body,
        context::Lowering,
    };
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ActionKind, Operation, ProgramKind};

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
    let enter = |id, phase, zone, tapped| ir::Instruction::Effect {
        result: ir::ResultId(6),
        operation: ir::Operation::Move {
            objects: ir::ObjectSet::InZone {
                objects: Box::new(ir::ObjectSet::Transition {
                    result: ir::ResultId(id),
                    phase,
                }),
                zone,
            },
            destination: ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
                arrival: ir::BattlefieldArrival {
                    states: vec![ir::BattlefieldState::Transformed],
                    tapped,
                    ..ir::BattlefieldArrival::default()
                },
            },
            qualifiers: Vec::new(),
        },
    };
    let draw = ir::Instruction::Effect {
        result: ir::ResultId(7),
        operation: ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(1),
        },
    };
    let lower = |instructions| {
        let mut scope = Scope {
            bindings: Bindings::with_source(),
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        body::lower_program(
            &mut Lowering::default(),
            &mut scope,
            &ir::Program { instructions },
        )?;
        Ok::<_, super::context::Refused>(scope.emitter.finish(ProgramKind::TriggerResolution))
    };
    let valid = enter(5, ir::ObjectPhase::After, ir::EventZone::Exile, false);
    let program = lower(vec![exile.clone(), valid.clone()]).unwrap();
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ManageLinkedExile,
            ..
        }
    )));
    assert!(!program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent { .. } | Operation::ProposeEventWithResult { .. }
    )));
    for invalid in [
        enter(4, ir::ObjectPhase::After, ir::EventZone::Exile, false),
        enter(5, ir::ObjectPhase::Before, ir::EventZone::Exile, false),
        enter(5, ir::ObjectPhase::After, ir::EventZone::Battlefield, false),
        enter(5, ir::ObjectPhase::After, ir::EventZone::Exile, true),
    ] {
        assert!(lower(vec![exile.clone(), invalid]).is_err());
    }
    assert!(lower(vec![valid.clone()]).is_err());
    assert!(lower(vec![exile.clone(), draw.clone(), valid.clone()]).is_err());
    // An instruction can follow the return.
    assert!(lower(vec![exile, valid, draw]).is_ok());
}

#[test]
fn delayed_arrivals_bind_the_exact_receipt_and_the_end_step() {
    use vizier_content_magic::delayed_arrivals::{capture, owner_return, producer};
    use vizier_rules::{Operation, RegionKind};
    let source=serde_json::from_value(serde_json::json!({
        "oracle_id":"631f04d6-5693-4414-a378-fd839c3b6f6d", "name":"Turn to Mist",
        "layout":"normal","mana_cost":"{1}{W/U}","type_line":"Instant",
        "oracle_text":"Exile target creature. Return that card to the battlefield under its owner's control at the beginning of the next end step."
    })).unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    let (child, (id, tag)) = catalog
        .abilities
        .iter()
        .find_map(|a| producer(&catalog, a).map(|pair| (a, pair)))
        .unwrap();
    let mut primary = catalog.program(id).unwrap().clone();
    assert_eq!(capture(&primary), Some(tag));
    primary.captures[0].tag += 1;
    assert_eq!(capture(&primary), None);
    primary.captures[0].tag = tag;
    for operation in &mut primary.operations {
        if let Operation::ResolveRegion { kind, .. } = operation {
            *kind = RegionKind::Battlefield;
        }
    }
    assert_eq!(capture(&primary), None);
    let mut payload = catalog
        .program(child.programs.resolution.unwrap())
        .unwrap()
        .clone();
    assert!(owner_return(&payload));
    payload.operations.remove(1);
    assert!(!owner_return(&payload));
    let mut wrong = child.clone();
    wrong.trigger.as_mut().unwrap().step = Some(crate::TriggerStep::Upkeep);
    assert_eq!(producer(&catalog, &wrong), None);
}
