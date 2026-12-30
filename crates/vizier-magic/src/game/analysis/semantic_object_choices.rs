//! Non-target choices use production object groups, never per-card selection rules.
use super::simulation_actions::Context;
use super::{SemanticDecisionAnswer, SemanticDecisionKind, SimulationError};
use crate::{BoundedDecisionChoices, MagicCommand};

pub(super) fn answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .object_group
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    request
        .bounded_selections(0)
        .map_err(super::semantic_choices::error)?;
    let mut request = request.clone();
    request.candidates = canonical_candidates(context, &request.candidates)?;
    if let Some(tested) = &context.tested_selection {
        let allowed = request
            .candidates
            .iter()
            .map(|candidate| context.handle(*candidate))
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
        let mut choices = Vec::new();
        if request.cancelable && limit > 0 {
            choices.push(SemanticDecisionKind::CancelObjects(request.kind));
        }
        for answer in tested {
            let mut objects = answer
                .iter()
                .map(|object| context.bound_object(*object))
                .collect::<Result<Vec<_>, _>>()?;
            if !request.ordered {
                objects.sort_unstable();
            }
            if objects.iter().any(|object| !allowed.contains(object))
                || objects
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != objects.len()
            {
                return Err(SimulationError::InvalidAction);
            }
            let answer = SemanticDecisionKind::Objects {
                kind: request.kind,
                objects,
            };
            if !choices.contains(&answer) && choices.len() < limit {
                choices.push(answer);
            }
        }
        // The bounded tested-answer generator does not enumerate every set.
        return Ok(BoundedDecisionChoices {
            choices,
            complete: false,
        });
    }
    let selections = request
        .bounded_selections(limit.saturating_sub(usize::from(request.cancelable)))
        .map_err(super::semantic_choices::error)?;
    let mut choices = Vec::new();
    if request.cancelable && limit > 0 {
        choices.push(SemanticDecisionKind::CancelObjects(request.kind));
    }
    for objects in selections.choices {
        choices.push(SemanticDecisionKind::Objects {
            kind: request.kind,
            objects: objects
                .into_iter()
                .map(|object| context.handle(object))
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(BoundedDecisionChoices {
        choices,
        complete: selections.complete && (!request.cancelable || limit > 0),
    })
}

pub(super) fn command(
    context: &Context,
    answer: &SemanticDecisionAnswer,
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .object_group
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != answer.player {
        return Err(SimulationError::InvalidAction);
    }
    match &answer.kind {
        SemanticDecisionKind::Objects { kind, objects } if *kind == request.kind => {
            Ok(MagicCommand::ChooseObjectGroup {
                decision_id: request.id,
                decision_revision: request.revision,
                objects: objects
                    .iter()
                    .map(|object| context.object(*object))
                    .collect::<Result<_, _>>()?,
            })
        }
        SemanticDecisionKind::CancelObjects(kind)
            if *kind == request.kind && request.cancelable =>
        {
            Ok(MagicCommand::DecisionCancellation {
                decision_id: request.id,
                decision_revision: request.revision,
            })
        }
        _ => Err(SimulationError::InvalidAction),
    }
}

pub(super) fn single_answers(
    context: &Context,
    limit: usize,
) -> Result<BoundedDecisionChoices<SemanticDecisionKind>, SimulationError> {
    let request = context
        .view
        .object_choice
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != context.view.viewer {
        return Err(SimulationError::InvalidAction);
    }
    request
        .bounded_selections(0)
        .map_err(super::semantic_choices::error)?;
    let mut request = request.clone();
    request.candidates = distinct_candidates(
        context,
        &canonical_candidates(context, &request.candidates)?,
    )?;
    let selections = request
        .bounded_selections(limit.saturating_sub(usize::from(request.cancelable)))
        .map_err(super::semantic_choices::error)?;
    let mut choices = Vec::new();
    if request.cancelable && limit > 0 {
        choices.push(SemanticDecisionKind::CancelObject);
    }
    for object in selections.choices {
        choices.push(SemanticDecisionKind::Object(context.handle(object)?));
    }
    Ok(BoundedDecisionChoices {
        choices,
        complete: selections.complete && (!request.cancelable || limit > 0),
    })
}

pub(super) fn single_command(
    context: &Context,
    answer: &SemanticDecisionAnswer,
) -> Result<MagicCommand, SimulationError> {
    let request = context
        .view
        .object_choice
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    if request.authority != answer.player {
        return Err(SimulationError::InvalidAction);
    }
    match answer.kind {
        SemanticDecisionKind::Object(object) => Ok(MagicCommand::ChooseObject {
            decision_id: request.id,
            decision_revision: request.revision,
            object: context.object(object)?,
        }),
        SemanticDecisionKind::CancelObject if request.cancelable => {
            Ok(MagicCommand::DecisionCancellation {
                decision_id: request.id,
                decision_revision: request.revision,
            })
        }
        _ => Err(SimulationError::InvalidAction),
    }
}

fn canonical_candidates(
    context: &Context,
    candidates: &[u64],
) -> Result<Vec<u64>, SimulationError> {
    let mut candidates = candidates
        .iter()
        .map(|candidate| Ok((context.handle(*candidate)?, *candidate)))
        .collect::<Result<Vec<_>, SimulationError>>()?;
    candidates.sort_by_key(|(handle, _)| *handle);
    Ok(candidates
        .into_iter()
        .map(|(_, candidate)| candidate)
        .collect())
}

/// One choice of a single object among candidates the rules cannot tell
/// apart is one choice: permanents of one class, and cards of one
/// definition and owner in one hand, library or graveyard -- the basic
/// lands a library search offers. Choosing among them only chose which
/// physical copy, and a search offered every one: Land Tax's three picks
/// from a library of basics took all of a search's budget. A group keeps
/// every copy, since it may take more than one.
///
/// Choices made one at a time into one resolution are a set, so cards are
/// chosen in one order: none that sorts before a card already chosen. Land
/// Tax's three basics from a library of three kinds were 27 sequences of
/// ten outcomes.
fn distinct_candidates(context: &Context, candidates: &[u64]) -> Result<Vec<u64>, SimulationError> {
    let ordered = distinct_from(context, candidates, context.chosen_cards.iter().max())?;
    // A choice that must go on after its earlier picks sorted high has only
    // cards below them left; the one order is then a dead end, and the
    // choice goes on in another.
    if ordered.is_empty() && !candidates.is_empty() {
        return distinct_from(context, candidates, None);
    }
    Ok(ordered)
}

/// One candidate of each interchangeable kind, none sorting below `floor`.
fn distinct_from(
    context: &Context,
    candidates: &[u64],
    floor: Option<&(vizier_content_magic::CardDefId, vizier_core::PlayerId)>,
) -> Result<Vec<u64>, SimulationError> {
    let mut seen = std::collections::BTreeSet::new();
    let mut distinct = Vec::with_capacity(candidates.len());
    for candidate in candidates.iter().copied() {
        let handle = context.handle(candidate)?;
        let class = interchangeable(context, handle, candidate);
        if let (
            Some(floor),
            Some(Interchangeable::Card {
                definition, owner, ..
            }),
        ) = (floor, &class)
            && (*definition, *owner) < *floor
        {
            continue;
        }
        if class.is_none_or(|class| seen.insert(class)) {
            distinct.push(candidate);
        }
    }
    Ok(distinct)
}

/// What makes a candidate interchangeable with another.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Interchangeable {
    /// A permanent of this class.
    Permanent(vizier_core::Hash256),
    /// A card of this definition and owner in this zone.
    Card {
        zone: u8,
        holder: Option<vizier_core::PlayerId>,
        definition: vizier_content_magic::CardDefId,
        owner: vizier_core::PlayerId,
    },
}

/// What makes a candidate interchangeable with another, if anything does.
fn interchangeable(
    context: &Context,
    handle: crate::AnalysisHandle,
    candidate: u64,
) -> Option<Interchangeable> {
    if let Some(class) = context.classes.get(&handle) {
        return Some(Interchangeable::Permanent(*class));
    }
    let view = &context.view;
    // A card in a hand, library or graveyard is what its definition says;
    // on the battlefield or the stack it carries status, choices and
    // effects, and only its class tells two apart.
    let (zone, holder, card) = view
        .zones
        .iter()
        .filter(|zone| {
            matches!(
                zone.kind,
                crate::state::ZoneKind::Hand
                    | crate::state::ZoneKind::Library
                    | crate::state::ZoneKind::Graveyard
            )
        })
        .flat_map(|zone| {
            zone.cards
                .iter()
                .map(move |card| (zone.kind as u8, zone.owner, card))
        })
        .chain(view.players.iter().flat_map(|player| {
            player
                .hand
                .iter()
                .map(move |card| (crate::state::ZoneKind::Hand as u8, Some(player.id), card))
        }))
        .find(|(_, _, card)| card.handle == candidate)?;
    Some(Interchangeable::Card {
        zone,
        holder,
        definition: card.definition,
        owner: card.owner,
    })
}
