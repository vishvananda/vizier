//! Rebuild direct multiplayer progress using permitted answers and explicit
//! root-only guesses for earlier concealed hand selections.
use std::collections::{BTreeMap, BTreeSet};

use super::restore_prior_groups;
use crate::game::in_flight::{ObjectGroupChoiceSpec, ObjectGroupSelection};
use crate::game::multiplayer_group_history as history;
use crate::{
    AnalysisHandle, MagicEngine, SemanticPriorDiscardPlacement, SemanticPriorObjectGroup,
    SemanticReferenceGraph, SemanticRootHypothesis, SimulationError,
};
use vizier_core::{DeterministicRng, ObjectId, PlayerId};

#[path = "semantic_root_pending_placement_prefix.rs"]
mod placement;

#[derive(Clone, Copy)]
pub(super) enum Target<'a> {
    Group(PlayerId, &'a ObjectGroupChoiceSpec),
    Placement(PlayerId, ObjectId, &'a [ObjectId]),
}
#[derive(Clone, Copy)]
pub(super) struct Prefix<'a> {
    pub groups: &'a [SemanticPriorObjectGroup],
    pub placements: &'a [SemanticPriorDiscardPlacement],
    pub target: Target<'a>,
}

pub(super) fn restore_prefix(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    hypothesis: &SemanticRootHypothesis,
    spell: ObjectId,
    prefix: Prefix<'_>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if prefix.groups.len() > 64
        || prefix.placements.len() > 64
        || hypothesis.concealed_group_answers.len() > 64
        || hypothesis.concealed_discard_placements.len() > 64
    {
        return Err(Error::InvalidObservation);
    }
    let permitted = restore_prior_groups(graph, bindings, prefix.groups)?;
    let mut visible = 0usize;
    let mut used = BTreeSet::new();
    let mut visible_placements = 0usize;
    let mut used_placements = BTreeSet::new();
    for step in 0..=128u32 {
        let players = history::prior_players(engine, spell).ok_or(Error::InvalidObservation)?;
        let placements =
            history::prior_placement_players(engine, spell).ok_or(Error::InvalidObservation)?;
        let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
        if players.len() != cursor.object_group_selections.len()
            || placements.len() != cursor.discard_placement_selections.len()
        {
            return Err(Error::InvalidObservation);
        }
        let current = history::current_choice(engine, spell);
        let current_placement = history::current_discard_placement(engine, spell);
        let done = match &prefix.target {
            Target::Group(expected_player, expected) => {
                current.as_ref().is_some_and(|(player, choice)| {
                    expected_player == player && expected.same_selection_domain(choice)
                })
            }
            Target::Placement(player, source, cards) => current_placement.as_ref().is_some_and(
                |(actual_player, actual_source, actual_cards)| {
                    player == actual_player && source == actual_source && *cards == actual_cards
                },
            ),
        };
        if done && visible == permitted.len() && visible_placements == prefix.placements.len() {
            if hypothesis
                .concealed_group_answers
                .keys()
                .any(|key| !used.contains(key))
                || hypothesis
                    .concealed_discard_placements
                    .keys()
                    .any(|key| !used_placements.contains(key))
            {
                return Err(Error::InvalidHypothesis);
            }
            return Ok(());
        }
        if step == 128 {
            return Err(Error::WorkBudget);
        }
        if let Some((player, source, cards)) = current_placement {
            let own = engine.decision_authority(player) == Some(graph.viewer);
            let selection = placement::answer(
                engine,
                graph,
                bindings,
                hypothesis,
                placement::Request {
                    ordinal: u32::try_from(placements.len()).map_err(|_| Error::WorkBudget)?,
                    player,
                    source,
                    cards: &cards,
                    permitted: if own {
                        prefix.placements.get(visible_placements)
                    } else {
                        None
                    },
                },
                &mut used_placements,
            )?;
            if own {
                visible_placements += 1;
            }
            let cursor = engine.in_flight.as_mut().ok_or(Error::InvalidObservation)?;
            cursor.discard_placement_selections.push(selection);
            cursor.refresh_hash();
            continue;
        }
        let (player, spec) = current.ok_or(Error::InvalidObservation)?;
        let ordinal = u32::try_from(players.len()).map_err(|_| Error::WorkBudget)?;
        let selection = if history::concealed_hand_choice(engine, graph.viewer, player, &spec) {
            let objects = concealed_answer(engine, hypothesis, ordinal, player, &spec, &mut used)?;
            ObjectGroupSelection {
                choice: spec,
                objects,
            }
        } else {
            let answer = permitted.get(visible).ok_or(Error::InvalidObservation)?;
            if prefix.groups[visible].decision_player != player
                || !answer.choice.same_selection_domain(&spec)
            {
                return Err(Error::InvalidObservation);
            }
            visible += 1;
            // Its unordered candidate set is validated above, but the
            // recipient's retained presentation order must re-export exactly.
            answer.clone()
        };
        let cursor = engine.in_flight.as_mut().ok_or(Error::InvalidObservation)?;
        cursor.object_group_selections.push(selection);
        cursor.refresh_hash();
    }
    Err(Error::WorkBudget)
}

pub(super) fn concealed_answer(
    engine: &MagicEngine,
    hypothesis: &SemanticRootHypothesis,
    ordinal: u32,
    player: PlayerId,
    spec: &ObjectGroupChoiceSpec,
    used: &mut BTreeSet<u32>,
) -> Result<Vec<ObjectId>, SimulationError> {
    use SimulationError as Error;
    if spec.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(Error::WorkBudget);
    }
    if let Some(answer) = hypothesis.concealed_group_answers.get(&ordinal) {
        if answer.player != player
            || answer.hand_slots.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        {
            return Err(Error::InvalidHypothesis);
        }
        let hand = engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(player)));
        let definitions = hypothesis
            .hands
            .get(&player)
            .ok_or(Error::InvalidHypothesis)?;
        let objects = answer
            .hand_slots
            .iter()
            .map(|slot| {
                let index = usize::try_from(*slot).map_err(|_| Error::InvalidHypothesis)?;
                let object = hand.get(index).copied().ok_or(Error::InvalidHypothesis)?;
                if engine.card_definition(object) != definitions.get(index).copied() {
                    return Err(Error::InvalidHypothesis);
                }
                Ok(object)
            })
            .collect::<Result<Vec<_>, _>>()?;
        validate_answer(spec, &objects)?;
        used.insert(ordinal);
        return Ok(objects);
    }
    let seed = hypothesis
        .concealed_group_seed
        .ok_or(Error::IncompleteKnowledge)?;
    let mut salt = ordinal.to_le_bytes().to_vec();
    salt.extend(player.0.to_le_bytes());
    let mut rng = DeterministicRng::new_domain(b"vizier-concealed-group-answer-v1", &salt, seed, 0);
    let lower = usize::try_from(spec.minimum).map_err(|_| Error::InvalidObservation)?;
    let upper = usize::try_from(spec.maximum)
        .map_err(|_| Error::InvalidObservation)?
        .min(spec.candidates.len());
    // An ordered answer arranges every candidate, so each permutation of them
    // is a possible answer.
    if lower > upper || spec.ordered && lower != spec.candidates.len() {
        return Err(Error::InvalidObservation);
    }
    let range = u64::try_from(upper - lower + 1).map_err(|_| Error::WorkBudget)?;
    let count = lower
        + usize::try_from(
            rng.uniform_index(range)
                .map_err(|_| Error::WorkBudget)?
                .result,
        )
        .map_err(|_| Error::WorkBudget)?;
    let mut remaining = spec.candidates.clone();
    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        let upper = u64::try_from(remaining.len()).map_err(|_| Error::WorkBudget)?;
        let index = usize::try_from(
            rng.uniform_index(upper)
                .map_err(|_| Error::WorkBudget)?
                .result,
        )
        .map_err(|_| Error::WorkBudget)?;
        objects.push(remaining.swap_remove(index));
    }
    validate_answer(spec, &objects)?;
    Ok(objects)
}

fn validate_answer(
    spec: &ObjectGroupChoiceSpec,
    objects: &[ObjectId],
) -> Result<(), SimulationError> {
    let count = u32::try_from(objects.len()).map_err(|_| SimulationError::InvalidHypothesis)?;
    if count < spec.minimum
        || count > spec.maximum
        || objects.iter().collect::<BTreeSet<_>>().len() != objects.len()
        || objects
            .iter()
            .any(|object| !spec.candidates.contains(object))
    {
        return Err(SimulationError::InvalidHypothesis);
    }
    Ok(())
}
