//! Public choices from the graveyards after a type choice (rules 101.4,
//! 400.2 and 404.1). Observers have no answer handle. The recipient rebuild
//! checks each completed answer against the original action and its bounds.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;
use vizier_rules::{ActionKind, ChoosingPlayers, Operation, ScalarChoiceKind, SelectorKind};

use crate::state::{DecisionValue, EvaluationRequest, ProgramEvaluation, ZoneKind};
use crate::{
    CardPack, MagicEngine, ObjectGroupChoiceKind, SemanticObjectReference, SemanticPendingSubject,
    SemanticReferenceGraph, SemanticResolvingReference,
};

/// Only the public pile and the answers of the matching visit may feed
/// the selection. A choice in a hand has no such visibility proof.
fn public_program(program: &vizier_rules::Program) -> bool {
    if super::public_domain(program) != Some(ScalarChoiceKind::CreatureType) {
        return false;
    }
    let ops = &program.operations;
    let Some(inputs) = ops.iter().find_map(|op| {
        let Operation::ApplyAction {
            kind: ActionKind::PlayersObjectSelection,
            inputs,
            ..
        } = op
        else {
            return None;
        };
        Some(inputs)
    }) else {
        return false;
    };
    let [_, players, candidates, minimum, maximum, hands] = inputs.as_slice() else {
        return false;
    };
    let constant = |register: &vizier_rules::Register, expected| {
        ops.iter().any(|item| {
            matches!(item, Operation::ConstInt { out, value }
            if out == register && *value == expected)
        })
    };
    constant(players, ChoosingPlayers::All.operand())
        && constant(minimum, 0)
        && constant(maximum, i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
        && constant(hands, 0)
        && ops.iter().any(|op| {
            let Operation::Select {
                out,
                selector: SelectorKind::ObjectsWithOwnersChosenType,
                inputs,
                ..
            } = op
            else {
                return false;
            };
            let [pile, types] = inputs.as_slice() else {
                return false;
            };
            out == candidates
                && ops.iter().any(|item| {
                    matches!(item, Operation::Select {
                    out, selector: SelectorKind::ObjectsInGraveyardsOfPlayers, ..
                } if out == pile)
                })
                && ops.iter().any(|item| {
                    matches!(item,
                    Operation::LoadCapture { capture_tag: super::TYPES, out } if out == types)
                })
        })
}

pub(in crate::game) fn public_request(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> bool {
    let Some(EvaluationRequest::PlayersObjectSelection(request)) = evaluation.requests.front()
    else {
        return false;
    };
    !request.hands
        && request.choosers == ChoosingPlayers::All
        && request.test.is_none()
        && request.descriptions.is_empty()
        && engine
            .pack
            .verified_program(evaluation.program)
            .is_some_and(|(program, _)| public_program(program))
}

pub(in crate::game) fn pinned(graph: &SemanticReferenceGraph, pack: &CardPack) -> bool {
    let (Some(group), Some(progress)) = (&graph.pending_object_group, &graph.resolution_progress)
    else {
        return false;
    };
    permitted(graph)
        && progress.answers.iter().all(|answer| {
            matches!(answer,
            DecisionValue::CreatureType(id) if pack.creature_types.contains(id))
        })
        && graph
            .stack
            .iter()
            .find(|entry| {
                group.subject == SemanticPendingSubject::ResolutionAbility(entry.object)
                    && entry.spell.is_none()
            })
            .and_then(|entry| entry.references.triggered.as_ref())
            .and_then(|trigger| pack.catalog().ability(trigger.definition))
            .and_then(|ability| ability.programs.resolution)
            .and_then(|id| pack.catalog().program(id))
            .is_some_and(public_program)
}

/// Check the active subject and all earlier public groups independently of
/// the native IDs. Skip only players with an empty domain.
pub(in crate::game) fn permitted(graph: &SemanticReferenceGraph) -> bool {
    let (Some(group), Some(progress), Some(control)) = (
        &graph.pending_object_group,
        &graph.resolution_progress,
        graph.decision_control,
    ) else {
        return false;
    };
    let SemanticPendingSubject::ResolutionAbility(handle) = group.subject else {
        return false;
    };
    if control.authority == graph.viewer
        || control.subject != group.decision_player
        || graph.resolving
            != Some(SemanticResolvingReference::Object(
                SemanticObjectReference::Present(handle),
            ))
        || group.source != Some(handle)
        || group.kind != ObjectGroupChoiceKind::LibrarySelection
        || group.minimum != 0
        || group.ordered
        || group.mandatory_payment
        || group.optional_sacrifice_or_damage
        || group.mode_position.is_some()
        || group.resource_payment.is_some()
        || group.combat_declaration.is_some()
        || !group.inspected.is_empty()
        || !group.prior_placements.is_empty()
        || !group.completed_sacrifice_slots.is_empty()
        || progress.wait != 1
        || progress.visit.is_some()
        || !progress.values.is_empty()
        || !progress.selections.is_empty()
    {
        return false;
    }
    let Some(players) = super::apnap(graph) else {
        return false;
    };
    if progress.answers.len() != players.len() {
        return false;
    }
    let mut prior = group.prior.iter();
    for (player, answer) in players.into_iter().zip(&progress.answers) {
        let DecisionValue::CreatureType(id) = answer else {
            return false;
        };
        let domain = graph
            .zones
            .iter()
            .filter(|zone| {
                graph.locations.regions.iter().any(|region| {
                    region.handle == zone.location.region
                        && region.configuration.kind == ZoneKind::Graveyard
                })
            })
            .flat_map(|zone| &zone.cards)
            .filter(|card| {
                card.owner == player && card.characteristics.type_line.subtypes.contains(id)
            })
            .map(|card| card.handle)
            .collect::<BTreeSet<_>>();
        if domain.is_empty() {
            continue;
        }
        let matches = |candidates: &[crate::AnalysisHandle], maximum: u32| {
            candidates.len() == domain.len()
                && usize::try_from(maximum).ok() == Some(domain.len())
                && candidates.iter().copied().collect::<BTreeSet<_>>() == domain
        };
        if player == group.decision_player {
            return prior.next().is_none() && matches(&group.candidates, group.maximum);
        }
        let Some(row) = prior.next() else {
            return false;
        };
        if row.decision_player != player
            || row.source != group.source
            || row.kind != group.kind
            || row.minimum != 0
            || row.ordered
            || !matches(&row.candidates, row.maximum)
            || !row.selected.iter().all(|handle| domain.contains(handle))
            || row.selected.iter().collect::<BTreeSet<_>>().len() != row.selected.len()
        {
            return false;
        }
    }
    false
}
