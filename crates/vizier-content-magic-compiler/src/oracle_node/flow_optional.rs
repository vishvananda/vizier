//! Optional actions during activated and triggered ability resolution (CR 603.5, 608.2c).
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, ProposalKind, choice_prefix};

use super::super::{
    bindings::{Extent, Resolution, Scope},
    body,
    context::{Lowered, Lowering, NodeCapability, same_ir},
    event_subject::Role,
    keyword_action, operation,
};

pub(super) fn staged_tap_state(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
    sole: bool,
) -> Option<Lowered<()>> {
    // The two answers of a tap or untap are scalar choices of the staged
    // resolution cursor, which checks the complete program before admission.
    // The single tap-state question takes only one announced permanent, its
    // controller's answer and a program that does nothing else.
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(actor),
                    action: ir::KeywordAction::TapOrUntap { object },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !same_ir(actor, decider) {
        return None;
    }
    let single = sole
        && scope.extent == Extent::Whole
        && matches!(decider, ir::PlayerRef::AbilityController)
        // A spliced text follows the instructions of another spell.
        && !lowering.spliced
        && keyword_action::announced_permanent(scope, object).is_some();
    (!single)
        .then(|| keyword_action::lower_staged_optional_tap_state(lowering, scope, decider, object))
}

fn move_sequence(body: &ir::Program) -> bool {
    body.instructions.len() > 1
        && body.instructions.iter().all(|step| {
            matches!(
                step,
                ir::Instruction::Effect {
                    operation: ir::Operation::Move { .. },
                    ..
                }
            )
        })
}

/// An exile of one announced target asks nothing more. Its move stays in the
/// frame of the "may", where a linked return finds it (rule 607.2a).
fn target_exile(body: &ir::Program) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Move {
                objects: ir::ObjectSet::One(ir::ObjectRef::Target { .. }),
                destination: ir::MovementDestination::Exile { .. },
                ..
            },
            ..
        }]
    )
}

/// Whether the "may" is a yes-or-no step of its own. It is, when the body
/// waits for a decision too: the resolution then pauses twice, first for an
/// answer of one value. `choice_prefix` admits or refuses the program. A draw
/// and a library search keep the form that has the engine's own procedure.
fn asks_first(scope: &Scope, operations: &[Operation]) -> bool {
    !operations.iter().all(choice_prefix::completes)
        && !operations.iter().any(draws)
        && scope.instruction_library.is_none()
        && !scope.inspected_library
        && !scope.single_library_search
}

fn draws(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    ) || vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .any(|block| block.iter().any(draws))
}

pub(super) fn trigger(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    body: &ir::Program,
) -> Lowered<()> {
    let action = match body.instructions.as_slice() {
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Draw {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(amount),
                    },
                ..
            },
        ] => Some((ActionKind::MayDrawCards, *amount)),
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::GainLife {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(amount),
                    },
                ..
            },
        ] => Some((ActionKind::OptionalLifeGain, *amount)),
        _ => None,
    };
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("optional resolution"),
        )
    };
    if scope.resolution != Resolution::Triggered {
        return Err(refuse(lowering));
    }
    let Some((kind, amount)) = action else {
        // The player announces targets when the trigger goes on the stack.
        // The later decision gates the entire body. A nested decision or
        // another payment would require a second continuation.
        if !scope.emitter.body_is_empty()
            || scope.optional_resolution
            || body.instructions.is_empty()
        {
            return Err(refuse(lowering));
        }
        // An optional copy of the cast spell gates one complete resolution.
        // Keep its captured object in the outer frame, where the engine
        // resumes the choice of new targets after the controller accepts.
        if let [
            ir::Instruction::Effect {
                operation: ir::Operation::CopyOnStack { object, .. },
                ..
            },
        ] = body.instructions.as_slice()
            && copies_observed(scope, object)
        {
            lowering.field("body", |lowering| {
                body::lower_program(lowering, scope, body)
            })?;
            scope.optional_resolution = true;
            return Ok(());
        }
        // All moves share one decision and one resolution frame. Opening
        // a separate branch here would hide the arrival registers needed
        // by later moves (CR 400.7).
        let operations = if move_sequence(body) || target_exile(body) {
            lowering.field("body", |lowering| {
                body::lower_program(lowering, scope, body)
            })?;
            if scope.scheduled.is_some() || scope.optional_target_hand_move {
                return Err(refuse(lowering));
            }
            Vec::new()
        } else {
            scope.optional_payment_context = true;
            let lowered = super::branch(lowering, scope, "body", body);
            scope.optional_payment_context = false;
            lowered?
        };
        if scope.optional_target_hand_move {
            if body.instructions.len() == 1 && operations.is_empty() && !scope.optional_resolution {
                return Ok(());
            }
            return Err(refuse(lowering));
        }
        if scope.payment.is_some()
            && scope.scheduled.is_some()
            && operations.is_empty()
            && !scope.optional_resolution
            && scope.object_choice.is_none()
        {
            return Ok(());
        }
        if scope.object_choice.is_some()
            || scope.payment.is_some()
            || scope.optional_resolution
            || scope.goad_action
        {
            return Err(refuse(lowering));
        }
        if asks_first(scope, &operations) || mills(body).is_some() {
            ask_when_able(lowering, scope, body, operations)?;
            return Ok(());
        }
        scope.optional_resolution = true;
        for operation in operations {
            scope.emitter.push(operation);
        }
        return Ok(());
    };
    if amount < 1 {
        return Err(refuse(lowering));
    }
    let player = scope.controller();
    let amount_register = scope.emitter.constant(amount);
    scope.emitter.require(Capability::PlayerDecision);
    operation::apply(
        scope,
        kind,
        vec![player, amount_register],
        u16::try_from(amount).unwrap_or(u16::MAX),
    );
    Ok(())
}

/// The number of cards that the body begins to mill from the library of the
/// controller.
fn mills(body: &ir::Program) -> Option<i64> {
    let Some(ir::Instruction::Effect {
        operation:
            ir::Operation::Mill {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(amount @ 1..),
            },
        ..
    }) = body.instructions.first()
    else {
        return None;
    };
    Some(*amount)
}

/// Ask the controller, then do the accepted operations. An optional action on
/// a stated number of objects can't be chosen while fewer of them exist, so
/// the player is then not asked (rule 608.2d).
fn ask_when_able(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
    operations: Vec<Operation>,
) -> Lowered<()> {
    let able = if let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseObjects {
                    objects,
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(count)),
                    ..
                },
            ..
        },
        ..,
    ] = body.instructions.as_slice()
        && *count > 1
    {
        let found = lowering.field("body", |lowering| {
            super::super::objects::lower_objects(lowering, scope, objects)
        })?;
        let super::super::objects::Objects::Set(set, _) = found else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("an optional choice of several of one object"),
            ));
        };
        let count = scope.emitter.constant(*count);
        Some(super::accepted_payment::at_least(scope, set, count))
    } else if let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    objects:
                        objects @ ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ir::ObjectKind::Permanent,
                            filter: ir::ObjectFilter::Subtype(_),
                        },
                    choose: Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1))),
                },
            ..
        },
        ..,
    ] = body.instructions.as_slice()
    {
        // 608.2d and 701.21a. An optional sacrifice is available only if
        // the decider controls an eligible, sacrificeable permanent.
        let available = operation::sacrifice::sacrificed_set(lowering, scope, objects)?;
        let player = scope.controller();
        let candidates = operation::sacrifice::under_control(lowering, scope, player, available)?;
        let one = scope.emitter.constant(1);
        Some(super::accepted_payment::at_least(scope, candidates, one))
    } else if let Some(count) = mills(body) {
        let player = scope.controller();
        Some(super::accepted_payment::library_holds(scope, player, count))
    } else {
        None
    };
    let mut conditions: Vec<_> = able.into_iter().collect();
    if let Some(endpoints) = scope.optional_counter_transfer.take() {
        conditions.extend(operation::transfer_conditions(scope, endpoints));
    }
    for _ in &conditions {
        scope.emitter.open_block();
    }
    let player = scope.controller();
    let accepted = super::accepted_payment::ask(scope, player);
    scope
        .emitter
        .push(super::conditional(accepted, false, operations, Vec::new()));
    for able in conditions.into_iter().rev() {
        let offer = scope.emitter.close_block();
        scope
            .emitter
            .push(super::conditional(able, false, offer, Vec::new()));
    }
    Ok(())
}

/// Whether a copy is of the spell that the trigger observed.
pub(in crate::oracle_node) fn copies_observed(scope: &Scope, object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject
    ) && matches!(scope.subject_role, Role::CastSpell | Role::OwnCast)
        || matches!(object, ir::ObjectRef::Source) && scope.subject_role == Role::OwnCast
}
