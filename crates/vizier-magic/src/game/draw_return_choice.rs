//! Public graveyard selections in place of a draw. A waiting viewer
//! can reconstruct the decision. Only its authority receives an action.
//! The ordinary selection prefix re-evaluates the complete domain and
//! compares it with the offered handles before the root can resume.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::{EvaluationValue, ObjectReference, RegionScope, ZoneKind};
use crate::{
    CardPack, MagicEngine, ObjectGroupChoiceKind, PlayerViewError, SemanticObjectReference,
    SemanticPendingSubject, SemanticReferenceGraph, SemanticResolvingReference,
    SemanticTriggerCapture, SimulationError,
};
use vizier_content_magic::{AbilityDefId, StaticRestriction};
use vizier_rules::{
    ActionKind, Capability, DrawRuleStep, Operation, ProposalKind, ProtectedPlayers, RegionKind,
};

/// Require the public region and the mandatory draw body, independently
/// of which other abilities the source has.
fn owns(pack: &CardPack, id: AbilityDefId) -> bool {
    let Some(ability) = pack.catalog().ability(id) else {
        return false;
    };
    let Some(body) = ability
        .programs
        .event_body
        .and_then(|id| pack.catalog().program(id))
    else {
        return false;
    };
    let capabilities = &body.required_capabilities;
    capabilities.contains(&Capability::CoreAction(ActionKind::ObjectSelection))
        && capabilities.contains(&Capability::CoreAction(ActionKind::LoseGame))
        && capabilities.contains(&Capability::DrawProposal)
        && capabilities.contains(&Capability::ZoneMoveProposal)
        && matches!(body.operations.first(), Some(Operation::ResolveRegion {
            kind: RegionKind::Graveyard, owner: Some(owner), ..
        }) if Some(owner) == body.parameters.first())
        && pack.ability_static_restrictions(ability).any(|(_, rule)| {
            matches!(rule, StaticRestriction::DrawRule(draw)
                if !draw.optional && draw.players == ProtectedPlayers::Controller
                    && draw.steps == [DrawRuleStep::EventBody])
        })
}

pub(super) fn public(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return false;
    };
    let InFlightStage::ObjectGroupChoice {
        kind: ObjectGroupChoiceKind::LibrarySelection,
        source: Some(source),
        minimum: 1,
        maximum: 1,
        ordered: false,
        candidates,
    } = &cursor.stage
    else {
        return false;
    };
    let Some(ability) = engine.stack_ability(object) else {
        return false;
    };
    if *source != object
        || ability.controller != cursor.decision_player
        || !owns(&engine.pack, ability.definition)
        || !cursor.object_group_selections.is_empty()
        || candidates.is_empty()
    {
        return false;
    }
    let graveyard = engine.location(ZoneKind::Graveyard, Some(cursor.decision_player));
    candidates.iter().all(|object| {
        engine
            .state
            .objects()
            .get(*object)
            .is_some_and(|row| row.location == graveyard)
    })
}

pub(super) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    graph
        .decision_control
        .is_some_and(|control| control.authority != graph.viewer)
        && public_rows(graph)
}

fn public_rows(graph: &SemanticReferenceGraph) -> bool {
    let Some(choice) = &graph.pending_object_group else {
        return false;
    };
    let SemanticPendingSubject::ResolutionAbility(object) = choice.subject else {
        return false;
    };
    if choice.kind != ObjectGroupChoiceKind::LibrarySelection
        || choice.source != Some(object)
        || graph.resolving
            != Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(object),
            ))
        || graph
            .decision_control
            .is_none_or(|control| control.subject != choice.decision_player)
        || choice.minimum != 1
        || choice.maximum != 1
        || choice.ordered
        || choice.mode_position.is_some()
        || choice.resource_payment.is_some()
        || choice.combat_declaration.is_some()
        || choice.mandatory_payment
        || choice.optional_sacrifice_or_damage
        || !choice.completed_sacrifice_slots.is_empty()
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || !choice.inspected.is_empty()
        || choice.candidates.is_empty()
    {
        return false;
    }
    let Some(region) = graph.locations.regions.iter().find(|region| {
        region.configuration.kind == ZoneKind::Graveyard
            && region.configuration.scope == RegionScope::Player(choice.decision_player)
    }) else {
        return false;
    };
    let Some(zone) = graph
        .zones
        .iter()
        .find(|zone| zone.location.region == region.handle)
    else {
        return false;
    };
    let mut offered = choice
        .candidates
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if offered.len() != choice.candidates.len() {
        return false;
    }
    for card in &zone.cards {
        if card.owner == choice.decision_player {
            offered.remove(&card.handle);
        }
    }
    offered.is_empty()
}

/// A direct draw instruction that still holds its amount bounds the
/// number of later draws. An earlier draw of the instruction may already
/// have completed. The count can therefore decrease at consecutive waits.
fn interrupted_amount(graph: &SemanticReferenceGraph, pack: &CardPack) -> Option<i64> {
    let evaluation = &graph.caller_frames.first()?.evaluation;
    let continuation = &evaluation.continuation;
    if !continuation.cursor.frames.is_empty() {
        return None;
    }
    let index = usize::try_from(continuation.cursor.root_next)
        .ok()?
        .checked_sub(1)?;
    let program = pack.catalog().program(evaluation.program)?;
    let Operation::ProposeEvent {
        kind: ProposalKind::Draw,
        inputs,
    } = program.operations.get(index)?
    else {
        return None;
    };
    let [_, count] = inputs.as_slice() else {
        return None;
    };
    let EvaluationValue::Int(amount) = continuation
        .registers
        .values
        .get(usize::from(count.index))?
        .as_ref()?
    else {
        return None;
    };
    Some(*amount)
}

/// The draw planner records either a positive number of subsequent draws
/// or zero with this rule and the rules already applied to this event.
/// No player slot, payment, hidden reference or prior choice is part of it.
fn pinned(graph: &SemanticReferenceGraph, pack: &CardPack) -> Option<bool> {
    let choice = graph.pending_object_group.as_ref()?;
    let SemanticPendingSubject::ResolutionAbility(object) = choice.subject else {
        return None;
    };
    let row = graph.stack.iter().find(|row| row.object == object)?;
    let announcement = row.references.triggered.as_ref()?;
    if !owns(pack, announcement.definition) {
        return None;
    }
    let Some(source @ SemanticObjectReference::Present(permanent)) = row.references.source else {
        return Some(false);
    };
    let history = &announcement.captures;
    let valid = if let [SemanticTriggerCapture::Integer(later)] = history.as_slice() {
        later.get() > 0 && interrupted_amount(graph, pack).is_none_or(|amount| later.get() < amount)
    } else if let [
        SemanticTriggerCapture::Integer(later),
        SemanticTriggerCapture::Object(first),
        rest @ ..,
    ] = history.as_slice()
    {
        later.get() == 0 && *first == source && rest.iter().enumerate().all(|(index, previous)| {
            matches!(previous, SemanticTriggerCapture::Object(SemanticObjectReference::Present(handle))
                if *handle != permanent && graph.battlefield.iter().any(|card| card.handle == *handle))
                && !rest[..index].contains(previous)
        })
    } else {
        false
    };
    Some(
        valid
            && !announcement.is_copy
            && announcement.color_words.is_empty()
            && announcement.controller == choice.decision_player
            && graph.battlefield.iter().any(|card| {
                card.handle == permanent
                    && card.characteristics.controller == Some(choice.decision_player)
                    && card
                        .characteristics
                        .abilities
                        .contains(&announcement.definition)
            })
            && public_rows(graph),
    )
}

pub(super) fn validate_pinned(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
) -> Result<(), PlayerViewError> {
    let valid = pinned(graph, pack);
    if valid == Some(false) || (valid.is_none() && permitted(graph)) {
        return Err(PlayerViewError::InconsistentFact("decision.draw_return"));
    }
    Ok(())
}

/// Re-check the actual rule after the root has installed static effects,
/// including the library-size guard. Rebuilding a pending object choice
/// alone would not establish that the draw could have been replaced.
pub(super) fn restore(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    let Some(valid) = pinned(graph, &engine.pack) else {
        return Ok(false);
    };
    let invalid = SimulationError::InvalidObservation;
    let ability = engine.stack_ability(subject.object()).ok_or(invalid)?;
    let ObjectReference::Live(source) = &ability.source else {
        return Err(invalid);
    };
    let definition = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .ok_or(invalid)?;
    if !valid
        || !super::draw_replacement_rules::live(engine.rules_query(), ability.controller)
            .map_err(|_| invalid)?
            .iter()
            .any(|rule| {
                rule.source == *source && definition.programs.continuous.contains(&rule.program)
            })
    {
        return Err(invalid);
    }
    Ok(true)
}
