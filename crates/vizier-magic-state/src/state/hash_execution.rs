use super::{
    BoundaryStage, ExecutionState, FlowAddress, FlowStatus, hash_entity_id, hash_len,
    hash_location, hash_object_id, hash_object_ids, hash_option_entity, hash_rules_source,
    hash_stack_choices, hash_typed_values, hash_u32_slice,
};
use crate::state::hash_key::{SequenceClass, StateHasher};

pub(in crate::state) fn hash_execution<H: StateHasher>(hash: &mut H, value: &ExecutionState) {
    match value {
        ExecutionState::Ready => hash.tag(1),
        ExecutionState::Running { flow, transaction } => {
            hash.tag(2);
            hash_entity_id(hash, flow.slot, flow.generation);
            hash_transaction(hash, transaction);
        }
        ExecutionState::AwaitingDecision {
            flow,
            transaction,
            decision,
            continuation,
        } => {
            hash.tag(3);
            hash_entity_id(hash, flow.slot, flow.generation);
            hash_transaction(hash, transaction);
            hash.sequence(SequenceClass::Decision, decision.id.0);
            hash.u32(decision.kind.0);
            hash.u32(decision.subject.0);
            hash.u32(decision.authority.0);
            hash_typed_values(hash, &decision.choices);
            hash.sequence(SequenceClass::Revision, decision.expected_revision.0);
            hash_continuation(hash, continuation);
        }
        ExecutionState::BoundaryWork { flow, stage } => {
            hash.tag(4);
            hash_entity_id(hash, flow.slot, flow.generation);
            hash.tag(match stage {
                BoundaryStage::StateBasedActions => 1,
                BoundaryStage::TriggerCollection => 2,
                BoundaryStage::TriggerPlacement => 3,
                BoundaryStage::PriorityGrant => 4,
                BoundaryStage::SubgameReturn => 5,
                BoundaryStage::Evaluation => 6,
            });
        }
        ExecutionState::Faulted { flow, code } => {
            hash.tag(5);
            hash_option_entity(hash, flow.map(|flow| (flow.slot, flow.generation)));
            hash.u32(code.0);
        }
        ExecutionState::SuspendedBySubgame {
            flow,
            child,
            source,
            controller,
            result_players,
            continuation,
        } => {
            hash.tag(6);
            hash_entity_id(hash, flow.slot, flow.generation);
            hash.u32(child.index());
            super::hash_object_reference(hash, source);
            hash.u32(controller.0);
            hash.tag(match result_players {
                vizier_content_magic::SubgameResultPlayers::Nonwinners => 1,
                vizier_content_magic::SubgameResultPlayers::Winners => 2,
                vizier_content_magic::SubgameResultPlayers::Participants => 3,
            });
            hash_continuation(hash, continuation);
        }
    }
}

fn hash_transaction<H: StateHasher>(hash: &mut H, value: &super::super::TransactionState) {
    hash.sequence(SequenceClass::Transaction, value.id.0);
    hash.sequence(SequenceClass::Command, value.command.0);
    hash.sequence(SequenceClass::Revision, value.base_revision.0);
    hash_len(hash, value.staged_events.len());
    for event in &value.staged_events {
        hash.event(*event);
    }
    hash_len(hash, value.proposals.len());
    for proposal in &value.proposals {
        hash_event_proposal(hash, proposal);
    }
    hash_len(hash, value.consumed_replacements.len());
    for effect in &value.consumed_replacements {
        hash.effect(*effect);
    }
    hash.value(&value.rng_checkpoint);
}

fn hash_event_proposal<H: StateHasher>(hash: &mut H, value: &super::super::EventProposal) {
    hash_rules_source(hash, &value.source);
    match &value.kind {
        super::super::EventProposalKind::Damage(damage) => {
            hash.tag(1);
            super::super::event_hash::hash_damage_event(hash, damage);
        }
        super::super::EventProposalKind::LifeChange {
            game,
            player,
            amount,
        } => {
            hash.tag(2);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.i64(amount.get());
        }
        super::super::EventProposalKind::ZoneChange(zone) => {
            hash.tag(3);
            super::super::event_hash::hash_zone_change(hash, zone);
        }
        super::super::EventProposalKind::DrawCards {
            game,
            player,
            count,
        } => {
            hash.tag(4);
            hash.u32(game.index());
            hash.u32(player.0);
            hash.u32(*count);
        }
        super::super::EventProposalKind::CounterChange {
            subject,
            kind,
            amount,
        } => {
            hash.tag(5);
            hash_counter_subject(hash, *subject);
            hash.u32(kind.0);
            hash.i64(amount.get());
        }
        super::super::EventProposalKind::CreateToken {
            game,
            controller,
            definition,
            destination,
            count,
        } => {
            hash.tag(6);
            hash.u32(game.index());
            hash.u32(controller.0);
            hash.u32(definition.index());
            hash_location(hash, *destination);
            hash.u32(*count);
        }
        super::super::EventProposalKind::Discard { object } => {
            hash.tag(7);
            hash_object_id(hash, *object);
        }
        super::super::EventProposalKind::TapState { object, tapped } => {
            hash.tag(8);
            hash_object_id(hash, *object);
            hash.bool(*tapped);
        }
    }
}

fn hash_counter_subject<H: StateHasher>(hash: &mut H, value: super::super::CounterSubject) {
    match value {
        super::super::CounterSubject::Object(object) => {
            hash.tag(1);
            hash_object_id(hash, object);
        }
        super::super::CounterSubject::Player { game, player } => {
            hash.tag(2);
            hash.u32(game.index());
            hash.u32(player.0);
        }
        super::super::CounterSubject::Team { game, team } => {
            hash.tag(3);
            hash.u32(game.index());
            hash.u32(team.0);
        }
    }
}

fn hash_continuation<H: StateHasher>(hash: &mut H, value: &super::super::ContinuationState) {
    hash.sequence(SequenceClass::Continuation, value.id.0);
    hash.u32(value.program.index());
    hash.u32(value.instruction);
    hash_u32_slice(hash, &value.frames);
    hash_typed_values(hash, &value.registers);
    hash_object_ids(hash, &value.live_objects);
    hash.u64(value.semantic_work);
    match &value.choices {
        Some(choices) => {
            hash.tag(1);
            hash_stack_choices(hash, choices);
        }
        None => hash.tag(0),
    }
}

pub(in crate::state) fn hash_scheduler<H: StateHasher>(
    hash: &mut H,
    value: &super::super::FlowScheduler,
) {
    hash_flow_address(hash, value.active);
    hash_len(hash, value.runnable.len());
    for address in &value.runnable {
        hash_flow_address(hash, *address);
    }
    match value.current {
        Some(address) => {
            hash.tag(1);
            hash_flow_address(hash, address);
        }
        None => hash.tag(0),
    }
    hash.sequence(SequenceClass::Ticket, value.next_ticket);
}

fn hash_flow_address<H: StateHasher>(hash: &mut H, value: FlowAddress) {
    hash.u32(value.game.index());
    hash_entity_id(hash, value.flow.slot, value.flow.generation);
}

pub(in crate::state) fn hash_flow_status<H: StateHasher>(hash: &mut H, value: &FlowStatus) {
    match value {
        FlowStatus::Runnable { ticket } => {
            hash.tag(1);
            hash.sequence(SequenceClass::Ticket, *ticket);
        }
        FlowStatus::AwaitingDecision { decision } => {
            hash.tag(2);
            hash.sequence(SequenceClass::Decision, decision.0);
        }
        FlowStatus::SuspendedBySubgame { child } => {
            hash.tag(3);
            hash.u32(child.index());
        }
        FlowStatus::Complete { event } => {
            hash.tag(4);
            hash.event(*event);
        }
    }
}
