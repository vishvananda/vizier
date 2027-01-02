//! The conditions of an intervening "if" (rule 603.4): one that joins the
//! event's own filter, and what an observer supplies to the others.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, ObjectStateFact, Operation, ProgramKind, QueryKind};

use super::subject::source_or;
use super::{NodeTrigger, lower_event};
use crate::oracle_node::condition_frame::{self, Frame};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::flow;
use crate::{
    AbilityZone, PlayerAction, TriggerCapture, TriggerEventKind, TriggerSpec, TriggerSubject,
};

/// "Whenever another creature dies, if it had a counter on it": the event
/// fixes the departed permanent's last-known information (rule 603.10a), so
/// both checks have one answer. The condition joins the event's own filter.
pub(in crate::oracle_node) fn departed_subject(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    condition: Option<&ir::Condition>,
) -> Option<NodeTrigger> {
    let (condition, inverted) = flow::polarity(condition?);
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter,
    } = condition
    else {
        return None;
    };
    let mut joined = event.clone();
    let (ir::EventSpec::ZoneChange {
        objects,
        from: Some(ir::EventZone::Battlefield),
        ..
    }
    | ir::EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects,
    }) = &mut joined
    else {
        return None;
    };
    // The host of an Aura or Equipment is observed as itself.
    if source_or(objects).0 || super::is_attached_host(objects) {
        return None;
    }
    let filter = if inverted {
        ir::ObjectFilter::Not(Box::new(filter.clone()))
    } else {
        filter.clone()
    };
    *objects = ir::ObjectFilter::AllOf(vec![objects.clone(), filter]);
    // A refused join leaves the refusals of the printed event and condition.
    let trigger = lowering.trial(|lowering| lower_event(lowering, &joined))?;
    (trigger.spec.subject == TriggerSubject::Any && trigger.alternatives.is_empty())
        .then_some(trigger)
}

/// What the observer of this trigger supplies to its condition program.
pub(super) fn frame(trigger: Option<&NodeTrigger>) -> Frame {
    let subject_is_source = trigger.is_some_and(|trigger| {
        trigger.spec.subject == TriggerSubject::Source && trigger.alternatives.is_empty()
    });
    // A reflexive ability is no observer. Its condition is read with the
    // source of the ability that creates it (rule 603.12).
    let general = trigger.is_some_and(|trigger| {
        trigger.spec.event == TriggerEventKind::Reflexive || evaluates_programs(trigger)
    });
    let attacker = trigger.is_some_and(attached_declaration);
    Frame {
        slot: "intervening if",
        general,
        source: general && !attacker || subject_is_source,
        subject_is_source,
        step_player: trigger.is_some_and(|trigger| {
            trigger.spec.event == TriggerEventKind::StepOrPhase && trigger.alternatives.is_empty()
        }),
        event_object: general && trigger.is_some_and(supplies_event_object),
        event_object_present: false,
        live: false,
        // A trigger that also observes a copy keeps no payment: the engine
        // gives its condition no number for a spell that was not cast.
        event_spell: trigger.is_some_and(|trigger| {
            trigger.spec.event == TriggerEventKind::SpellCast
                && trigger.spec.additional_events.is_empty()
                && trigger.alternatives.is_empty()
        }),
        source_attacked: trigger.is_some_and(|trigger| {
            std::iter::once(&trigger.spec)
                .chain(&trigger.alternatives)
                .all(|spec| {
                    spec.event == TriggerEventKind::AttackersDeclared
                        && spec.additional_events.is_empty()
                        && spec.subject == TriggerSubject::Source
                })
        }),
    }
}

/// Each observer of these events admits a condition program, and the engine
/// tests it as the event is observed and again as the ability resolves (rule
/// 603.4). The program's source is the ability's source.
///
/// An attached-object subject stays out, because the engine gives such a
/// program the host where this frame expects the source. The exception is a
/// declared attack, whose condition reads the host by its event role.
fn evaluates_programs(trigger: &NodeTrigger) -> bool {
    std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .all(|spec| {
            (spec.subject != TriggerSubject::AttachedObject || attached_declaration(trigger))
                && std::iter::once(&spec.event)
                    .chain(&spec.additional_events)
                    .all(|event| tests_condition(*event))
        })
}

/// "Whenever enchanted creature attacks": the observer stores the attacking
/// permanent and nothing else (rule 508.1).
fn attached_declaration(trigger: &NodeTrigger) -> bool {
    trigger.alternatives.is_empty()
        && trigger.spec.subject == TriggerSubject::AttachedObject
        && trigger.spec.event == TriggerEventKind::AttackersDeclared
        && trigger.spec.additional_events.is_empty()
        && trigger.captures.as_deref().unwrap_or_default().is_empty()
}

fn tests_condition(event: TriggerEventKind) -> bool {
    match event {
        TriggerEventKind::ZoneChange
        | TriggerEventKind::StepOrPhase
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::SpellCast
        | TriggerEventKind::Damage
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::DrawCard
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::LifeGain
        | TriggerEventKind::LifeChange
        | TriggerEventKind::PlayerAction(_)
        | TriggerEventKind::ObjectAct(_)
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::LandPlayed => true,
        TriggerEventKind::EvidenceCollected
        | TriggerEventKind::Reflexive
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::PhasesOut => false,
    }
}

/// Whether an event of `trigger` is observed before the state records the
/// blocks of the declaration.
fn observes_blocks(trigger: &NodeTrigger) -> bool {
    std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .flat_map(|spec| std::iter::once(&spec.event).chain(&spec.additional_events))
        .any(|event| {
            matches!(
                event,
                TriggerEventKind::AttackerUnblocked
                    | TriggerEventKind::BecomesBlocking
                    | TriggerEventKind::BecomesBlocked
                    | TriggerEventKind::CombatBlock
                    | TriggerEventKind::CreatureBlocks
            )
        })
}

/// Whether the program reads who blocks or is blocked. One pass over the
/// operations and their predicates.
fn reads_blocks(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        let predicate = if let Operation::SelectMatching { predicate, .. } = operation {
            Some(predicate)
        } else if let Operation::CountMoves { predicate, .. } = operation {
            predicate.as_ref()
        } else {
            None
        };
        predicate.is_some_and(tests_blocks)
            || matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep,
                    ..
                }
            )
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(reads_blocks)
    })
}

fn tests_blocks(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) = predicate {
        return parts.iter().any(tests_blocks);
    }
    if let ObjectPredicate::Not(inner) = predicate {
        return tests_blocks(inner);
    }
    matches!(
        predicate,
        ObjectPredicate::Blocking
            | ObjectPredicate::BlockRelation { .. }
            | ObjectPredicate::State(ObjectStateFact::Blocked | ObjectStateFact::Unblocked)
    )
}

/// Lower an intervening "if" with what the observer of `trigger` supplies.
pub(super) fn lower(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    trigger: Option<&NodeTrigger>,
) -> Lowered<vizier_rules::Program> {
    let supplied = frame(trigger);
    // "If you chose ... as your Ring-bearer" is a fact of the temptation,
    // which the choice fixed (rule 701.54a). It is tested once, as the event
    // happens, when the current Ring-bearer is the creature chosen.
    if let ir::Condition::RingBearerChosen(filter) = condition
        && supplied.general
        && trigger.is_some_and(observes_temptation)
    {
        let mut program = condition_frame::lower(lowering, &current_bearer(filter), supplied)?;
        program.kind = ProgramKind::TriggerEventCondition;
        return Ok(program);
    }
    // Only a comparison or the active player is read without the frame of a
    // tested event. Each other reading needs an observer that supplies it.
    if !trigger.is_some_and(evaluates_programs) {
        return lowering
            .trial(|lowering| condition_frame::lower(lowering, condition, supplied))
            .ok_or_else(|| {
                lowering.refuse(
                    "Condition",
                    condition,
                    NodeCapability::Engine("intervening condition of this observed event"),
                )
            });
    }
    let program = if supplied.general && trigger.is_some_and(|trigger| trigger.attacker_is_active) {
        condition_frame::lower_with_attacked_player(lowering, condition, supplied)
    } else if supplied.general
        && trigger.is_some_and(|trigger| {
            !attached_declaration(trigger) && crate::oracle_node::event_player::supplied(trigger)
        })
    {
        condition_frame::lower_with_event_player(lowering, condition, supplied)
    } else {
        condition_frame::lower(lowering, condition, supplied)
    }?;
    if trigger.is_some_and(observes_blocks) && reads_blocks(&program.operations) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("block state before the block is recorded"),
        ));
    }
    Ok(program)
}

/// Whether the observer of each event stores the event's object as the first
/// object of the ability, before it asks the condition. The program reads it
/// by role. A zone change and a cast do so, as does an observer that keeps
/// each permanent a filter describes, and a creature's hit on a player, which
/// keeps its dealer for a program that names it. A departure keeps the
/// permanent as it last existed (rule 603.10a), so a capture of the new object
/// is not the event's object.
///
/// A body can add captures, so the frame asks this again when they are known.
pub(in crate::oracle_node) fn supplies_event_object(trigger: &NodeTrigger) -> bool {
    if attached_declaration(trigger) {
        return true;
    }
    let captures = trigger.captures.as_deref().unwrap_or_default();
    std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .all(|spec| {
            let departed = spec.from_zone == Some(AbilityZone::Battlefield);
            // The new object of an entry is the permanent that entered.
            let entered = !departed && spec.to_zone == Some(AbilityZone::Battlefield);
            let observed_object = captures.is_empty()
                || (spec.event == TriggerEventKind::ZoneChange
                    && (departed && captures == [TriggerCapture::ZoneChangePredecessor]
                        || entered && captures == [TriggerCapture::ZoneChangeSuccessor]));
            spec.additional_events.is_empty()
                && (matches!(
                    spec.event,
                    TriggerEventKind::ZoneChange | TriggerEventKind::SpellCast
                ) && spec.subject != TriggerSubject::DamagedByAttachedSourceThisTurn
                    // A group of objects has no one object of the event.
                    && spec.subject != TriggerSubject::SimultaneousMatching
                    && observed_object
                    || crate::oracle_node::group_trigger::is_described(spec)
                        && matches!(captures, [] | [TriggerCapture::DefendingPlayer])
                    || captures.is_empty() && hits_a_player(spec))
        })
}

/// "Whenever a creature you control deals combat damage to a player". The
/// observer keeps one dealer for each hit (rule 603.2c).
pub(in crate::oracle_node) fn hits_a_player(spec: &TriggerSpec) -> bool {
    spec.event == TriggerEventKind::Damage
        && spec.object_filter == Some(crate::TargetSpecPredicate::Player)
        && matches!(
            spec.subject,
            TriggerSubject::ControlledCreatureCombatDamage
                | TriggerSubject::ControlledCreatureSubtypeCombatDamage(_)
        )
}

fn observes_temptation(trigger: &NodeTrigger) -> bool {
    std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .all(|spec| {
            spec.event == TriggerEventKind::PlayerAction(PlayerAction::RingTempts)
                && spec.additional_events.is_empty()
        })
}

/// "You control a Ring-bearer that `filter` describes."
fn current_bearer(filter: &ir::ObjectFilter) -> ir::Condition {
    ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Battlefield,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::State(ir::ObjectState::RingBearer),
                filter.clone(),
            ]),
        })),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    }
}
