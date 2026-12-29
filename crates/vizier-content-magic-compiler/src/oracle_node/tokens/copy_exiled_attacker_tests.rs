//! Complete printed exile, modified copy, and conditional delayed exile.
use crate::oracle_node::frame::NodeAbility;
use vizier_content_magic::token_copy_program::CopyChange;
use vizier_rules::{CREATED_OBJECTS_CAPTURE, Operation, ProposalKind};

#[test]
fn printed_sauron_exiled_card_copy_keeps_its_creation_for_the_delayed_trigger() {
    let source = serde_json::from_str(include_str!("sauron_source.json")).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let mut audit = grammar.audit_nodes(&source).expect("printed grammar");
    assert!(
        audit.iter().all(|ability| ability.refusals.is_empty()),
        "{audit:?}"
    );
    let ability = audit
        .iter_mut()
        .find_map(|ability| match ability.lowered.take() {
            Some(NodeAbility::Triggered(trigger)) => Some(trigger),
            Some(_) | None => None,
        })
        .expect("attack trigger");
    let body = &ability.body;
    let [token] = body.tokens.as_slice() else {
        panic!("one copy definition")
    };
    assert!(token.copy_target);
    assert_eq!((token.power, token.toughness), (3, 3));
    assert_eq!(token.subtypes, ["Wraith"]);
    assert!(token.keywords.contains(&crate::GrantedKeyword::Menace));
    for change in [
        CopyChange::SetPowerToughness,
        CopyChange::SetColors,
        CopyChange::SetCreatureTypes,
        CopyChange::AddAbilities,
    ] {
        assert!(token.copy_changes.contains(&change), "{change:?}");
    }
    let (created, inputs) = body
        .program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::CreateTokenCopy,
                inputs,
            } = op
            else {
                return None;
            };
            Some((*out, inputs))
        })
        .expect("creation retains its exact result");
    assert_eq!(inputs.len(), 6, "both tapped and attacking entry operands");
    for flag in &inputs[4..] {
        assert!(
            body.program
                .operations
                .iter()
                .any(|operation| matches!(operation,
            Operation::ConstBool { out, value: true } if out == flag))
        );
    }
    assert!(body.program.operations.contains(&Operation::Capture {
        capture_tag: CREATED_OBJECTS_CAPTURE,
        value: created,
    }));
    let scheduled = body.scheduled.as_ref().expect("end-step trigger");
    let NodeAbility::Triggered(delayed) = &scheduled.ability else {
        panic!("delayed trigger")
    };
    assert_eq!(
        delayed.body.program,
        vizier_content_magic::captured_set_exile_unless_source_ring_bearer_program()
    );
}

use super::{Entry, attacking_exiled_card, lower};
use crate::oracle_node::{
    bindings::{Extent, Scope},
    context::Lowering,
    objects::Objects,
    tokens::created,
    transition,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, ProgramKind, RegionKind, SelectorKind, ValueType};

fn pending_card() -> Scope {
    let mut scope = Scope::default();
    let target = scope.emitter.parameter(ValueType::Target);
    let region = scope.emitter.parameter(ValueType::Region);
    let player = scope.emitter.parameter(ValueType::Player);
    scope.bindings.card_targets.insert(target);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.begin_body();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![target, region, player],
    });
    assert!(scope.emitter.remember_move(7));
    scope.transition_producers.insert(7);
    scope.result = Some(8);
    scope
}

fn reference(result: u32, index: u32, phase: ir::ObjectPhase) -> ir::ObjectRef {
    ir::ObjectRef::Result {
        result: ir::ResultId(result),
        index,
        phase,
    }
}

fn token(count: i64) -> ir::TokenSpec {
    serde_json::from_value(serde_json::json!({
        "amount": {"kind":"Constant", "args":count},
        "recipe": {"Copy":{"object":{"kind":"Result","args":{"result":7,"index":0,"phase":"After"}},"exceptions":[]}},
        "words":"CreatingEffect"
    })).unwrap()
}

fn controller() -> ir::PlayerSet {
    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
}

fn attacking() -> Entry {
    Entry {
        tapped: true,
        attacking: true,
        counted: false,
    }
}

#[test]
fn exiled_attacking_copy_requires_one_card_and_its_exact_after_result() {
    let card = reference(7, 0, ir::ObjectPhase::After);
    let scope = pending_card();
    assert!(attacking_exiled_card(
        &scope,
        &controller(),
        &token(1),
        attacking(),
        &card
    ));
    for other in [
        reference(8, 0, ir::ObjectPhase::After),
        reference(7, 1, ir::ObjectPhase::After),
        reference(7, 0, ir::ObjectPhase::Before),
    ] {
        assert!(!attacking_exiled_card(
            &scope,
            &controller(),
            &token(1),
            attacking(),
            &other
        ));
    }
    assert!(!attacking_exiled_card(
        &scope,
        &controller(),
        &token(2),
        attacking(),
        &card
    ));
    assert!(!attacking_exiled_card(
        &scope,
        &ir::PlayerSet::All,
        &token(1),
        attacking(),
        &card
    ));
    let mut permanent = pending_card();
    permanent.bindings.card_targets.clear();
    assert!(!attacking_exiled_card(
        &permanent,
        &controller(),
        &token(1),
        attacking(),
        &card
    ));
    let mut unrecorded = pending_card();
    unrecorded.transition_producers.clear();
    assert!(!attacking_exiled_card(
        &unrecorded,
        &controller(),
        &token(1),
        attacking(),
        &card
    ));
}

#[test]
fn prior_move_must_be_a_face_up_exile() {
    let mut scope = Scope {
        extent: Extent::Step,
        result: Some(7),
        ..Scope::default()
    };
    scope.emitter.begin_body();
    let source: ir::ObjectSet = serde_json::from_value(serde_json::json!({
        "kind":"One", "args":{"kind":"Target","args":{"slot":0,"index":0}}
    }))
    .unwrap();
    let face_up: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceUp"}
    }))
    .unwrap();
    let face_down: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "Exile":{"arrival":{"counters":[],"states":[]},"visibility":"FaceDown"}
    }))
    .unwrap();
    assert!(transition::can_bind(&scope, &source, &face_up));
    assert!(!transition::can_bind(&scope, &source, &face_down));
}

#[test]
fn exiled_attacking_copy_uses_filtered_arrivals_and_its_own_receipt() {
    let mut scope = pending_card();
    let object = reference(7, 0, ir::ObjectPhase::After);
    lower(
        &mut Lowering::default(),
        &mut scope,
        &controller(),
        &token(1),
        attacking(),
        &object,
        &[],
    )
    .expect("single exiled card copy");
    let named = ir::ObjectSet::Created(ir::ResultId(8));
    assert!(matches!(
        created::set(&mut Lowering::default(), &mut scope, &named, 8),
        Ok(Objects::Set(_, _))
    ));
    assert!(created::set(&mut Lowering::default(), &mut scope, &named, 9).is_err());
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    let (copy_out, inputs) = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::CreateTokenCopy,
                inputs,
            } = op
            else {
                return None;
            };
            Some((*out, inputs))
        })
        .expect("copy proposal owns the result");
    assert_eq!(copy_out.value_type, ValueType::ObjectSet);
    let source = inputs[0];
    assert_eq!(source.value_type, ValueType::ObjectSet);
    let region = program
        .operations
        .iter()
        .find_map(|op| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetInRegion,
                inputs,
                maximum: 1,
            } = op
            else {
                return None;
            };
            (*out == source).then(|| inputs[1])
        })
        .expect("only the moved arrivals in exile can be copied");
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ResolveRegion { out, kind: RegionKind::Exile, owner: None } if *out == region)));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            ..
        }
    )));
}

#[test]
fn attacking_copy_near_misses_cannot_fall_back_to_a_sole_object_query() {
    for object in [
        reference(7, 0, ir::ObjectPhase::Before),
        reference(7, 1, ir::ObjectPhase::After),
    ] {
        assert!(
            lower(
                &mut Lowering::default(),
                &mut pending_card(),
                &controller(),
                &token(1),
                attacking(),
                &object,
                &[]
            )
            .is_err()
        );
    }
    let object = reference(7, 0, ir::ObjectPhase::After);
    assert!(
        lower(
            &mut Lowering::default(),
            &mut pending_card(),
            &controller(),
            &token(2),
            attacking(),
            &object,
            &[]
        )
        .is_err()
    );
    assert!(
        lower(
            &mut Lowering::default(),
            &mut pending_card(),
            &ir::PlayerSet::All,
            &token(1),
            attacking(),
            &object,
            &[]
        )
        .is_err()
    );
    let mut permanent = pending_card();
    permanent.bindings.card_targets.clear();
    assert!(
        lower(
            &mut Lowering::default(),
            &mut permanent,
            &controller(),
            &token(1),
            attacking(),
            &object,
            &[]
        )
        .is_err()
    );
}
