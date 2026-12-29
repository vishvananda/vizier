//! "Exile them at the beginning of the next end step": a delayed trigger over
//! exactly the tokens that this resolution created (603.7, 603.7c). The body
//! is one of the captured-set payloads, so a token that left does nothing.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, Capability, CaptureKind, CaptureSpec, Operation, Program,
    Register, ValueType,
};

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::Objects;

/// `None` when the body reads neither a creation nor an affected set of this
/// program.
pub(super) fn register(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let (objects, payload) = body_payload(body)?;
    let held = if let ir::ObjectSet::Created(receipt) = objects
        // One creation has a result of its own. A copy of each object is read
        // from what entered during the instruction.
        && (scope.creations.contains_key(&receipt.0)
            || super::super::performed::created(scope, receipt.0))
    {
        Held::Created(receipt.0)
    } else if let ir::ObjectSet::Affected(result) = objects {
        // "Those creatures": the set that an earlier instruction took as it
        // was applied (rules 608.2c and 611.2c).
        Held::Set(scope.affected_sets.get(&result.0)?.0)
    } else {
        return None;
    };
    Some(schedule(
        lowering,
        scope,
        operation,
        (objects, held),
        payload,
    ))
}

/// Select only complete delayed bodies whose payload has a canonical program.
fn body_payload(body: &ir::Program) -> Option<(&ir::ObjectSet, Program)> {
    match body.instructions.as_slice() {
        [ir::Instruction::Effect { operation, .. }] => payload(operation),
        [
            ir::Instruction::If {
                condition,
                then,
                otherwise,
            },
        ] if otherwise.instructions.is_empty() => {
            let ir::Condition::Not(inner) = condition else {
                return None;
            };
            let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
                return None;
            };
            // Reuse the movement checks, but neither a different operation nor
            // an affected set is a created-token conditional exile.
            let ir::Operation::Move {
                objects: ir::ObjectSet::Created(_),
                ..
            } = operation
            else {
                return None;
            };
            let (objects, _) = payload(operation)?;
            let program = conditional_exile(inner)?;
            Some((objects, program))
        }
        _ => None,
    }
}

fn conditional_exile(condition: &ir::Condition) -> Option<Program> {
    Some(match condition {
        ir::Condition::PlayerState {
            player: ir::PlayerRef::AbilityController,
            state: ir::PlayerState::CitysBlessing,
        } => vizier_content_magic::captured_set_exile_unless_blessed_program(),
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter:
                ir::ObjectFilter::SameObject(ir::ObjectRef::RingBearer(
                    ir::PlayerRef::AbilityController,
                )),
        } => vizier_content_magic::captured_set_exile_unless_source_ring_bearer_program(),
        ir::Condition::Primitive { .. }
        | ir::Condition::Searched(_)
        | ir::Condition::TargetsMatch { .. }
        | ir::Condition::WasCastFrom { .. }
        | ir::Condition::ExistsPlayer { .. }
        | ir::Condition::PaymentChosen(_)
        | ir::Condition::PlayerIsActive(_)
        | ir::Condition::AllOf(_)
        | ir::Condition::AnyOf(_)
        | ir::Condition::Not(_)
        | ir::Condition::ObjectMatches { .. }
        | ir::Condition::Compare { .. }
        | ir::Condition::CoinFlip { .. }
        | ir::Condition::PlayerTook { .. }
        | ir::Condition::Window(_)
        | ir::Condition::PlayerState { .. }
        | ir::Condition::ChosenWord(_)
        | ir::Condition::GiftPromised(_)
        | ir::Condition::MostVotes { .. }
        | ir::Condition::VotedFor { .. }
        | ir::Condition::Voted(_)
        | ir::Condition::ItsNeitherDayNorNight
        | ir::Condition::SameTeam { .. }
        | ir::Condition::ItsNight
        | ir::Condition::PlayerAttacks { .. }
        | ir::Condition::SubsetMeets { .. }
        | ir::Condition::PlayerDid { .. }
        | ir::Condition::ValueChosen(_)
        | ir::Condition::Outcome(_)
        | ir::Condition::AllVotedFor(_)
        | ir::Condition::MostCommonColor { .. }
        | ir::Condition::GraveyardPosition { .. }
        | ir::Condition::GraveyardDirectlyAbove { .. }
        | ir::Condition::AsCast { .. }
        | ir::Condition::PlayerIn { .. }
        | ir::Condition::ValueChosenIs(_)
        | ir::Condition::ChoseExtreme { .. }
        | ir::Condition::HadExtreme { .. }
        | ir::Condition::VotedAs { .. }
        | ir::Condition::CoinCameUp { .. }
        | ir::Condition::TargetCount { .. }
        | ir::Condition::ChoseNth { .. }
        | ir::Condition::IsPrime(_)
        | ir::Condition::WonSubgame { .. }
        | ir::Condition::CompletedDungeon { .. }
        | ir::Condition::NotedForDraft { .. }
        | ir::Condition::FirstDrawInOwnDrawStep(_)
        | ir::Condition::RingBearerChosen(_)
        | ir::Condition::MovedToOwnersLibrary { .. }
        | ir::Condition::CastPerformed(_)
        | ir::Condition::LeftRavnicanGuild(_)
        | ir::Condition::InRavnicanGuildColor { .. }
        | ir::Condition::PlayedSubgame(_)
        | ir::Condition::PhysicalFlip { .. }
        | ir::Condition::PlayerPaymentChosen { .. }
        | ir::Condition::EventWasSacrifice
        | ir::Condition::PaymentAlternative { .. } => return None,
    })
}

/// The set that the trigger captures.
#[derive(Clone, Copy)]
enum Held {
    /// What a creation of this program made.
    Created(u32),
    /// A set that this program holds already.
    Set(Register),
}

/// The engine program of a printed movement of the whole set.
fn payload(action: &ir::Operation) -> Option<(&ir::ObjectSet, Program)> {
    if let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = action
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Some((objects, vizier_content_magic::captured_set_exile_program()));
    }
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects,
        choose: None,
    } = action
    {
        return Some((
            objects,
            vizier_content_magic::mobilize_program::sacrifice_program(),
        ));
    }
    if let ir::Operation::Destroy {
        objects,
        regeneration,
    } = action
    {
        return Some((
            objects,
            vizier_content_magic::captured_set_destroy_program(*regeneration),
        ));
    }
    None
}

fn schedule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (objects, held): (&ir::ObjectSet, Held),
    payload: Program,
) -> Lowered<()> {
    let Some(boundary) = super::general::boundary(operation) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger of a created set that waits for an event"),
        ));
    };
    // A mode of a spell or of a trigger is a resolution of its own ability.
    // The captured set is for the schedule, so instructions can follow.
    if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode)
        || scope.scheduled.is_some()
        || scope.loop_player.is_some()
        || !scope.emitter.capture_available(CREATED_OBJECTS_CAPTURE)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger of created tokens in this frame"),
        ));
    }
    let created = match held {
        Held::Set(set) => set,
        Held::Created(receipt)
            if !scope.emitter.at_root()
                && (vizier_content_magic::is_captured_set_exile_unless_blessed(&payload)
                    || vizier_content_magic::is_captured_set_exile_unless_source_ring_bearer(
                        &payload,
                    )) =>
        {
            let local = scope
                .creations
                .get(&receipt)
                .and_then(|inputs| scope.emitter.local_creation_receipt(inputs));
            local.ok_or_else(|| {
                lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine(
                        "conditional delayed trigger without a local creation result",
                    ),
                )
            })?
        }
        Held::Created(receipt) => {
            let Objects::Set(created, _) =
                super::super::tokens::created::set(lowering, scope, objects, receipt)?
            else {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("delayed trigger of this created set"),
                ));
            };
            created
        }
    };
    scope.emitter.capture(CaptureSpec {
        tag: CREATED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: CREATED_OBJECTS_CAPTURE,
        value: created,
    });
    let linked = scope.ability();
    let timing = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: timing,
        value: boundary,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ScheduleProgram));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleProgram,
        inputs: vec![linked, timing],
        continuation_slot: None,
        item_bound: 1,
    });
    scope.scheduled = Some(Box::new(super::super::group::scheduled_part(
        crate::TriggerStep::from(boundary.step),
        payload,
    )));
    Ok(())
}

#[cfg(test)]
#[path = "delayed_created_conditional_tests.rs"]
mod conditional_tests;
