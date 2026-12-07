//! Restore permitted placements or explicit, independently sampled private guesses.
use crate::game::in_flight::DiscardPlacementSelection;
use crate::{
    AnalysisHandle, MagicEngine, SemanticPriorDiscardPlacement, SemanticReferenceGraph,
    SemanticRootHypothesis, SimulationError,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{DeterministicRng, ObjectId, PlayerId};

#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    pub ordinal: u32,
    pub player: PlayerId,
    pub source: ObjectId,
    pub cards: &'a [ObjectId],
    pub permitted: Option<&'a SemanticPriorDiscardPlacement>,
}

pub(super) fn answer(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    hypothesis: &SemanticRootHypothesis,
    request: Request<'_>,
    used: &mut BTreeSet<u32>,
) -> Result<DiscardPlacementSelection, SimulationError> {
    use SimulationError as Error;
    if request.cards.is_empty() || request.cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(Error::InvalidObservation);
    }
    let library_top = if engine.decision_authority(request.player) == Some(graph.viewer) {
        let prior = request.permitted.ok_or(Error::InvalidObservation)?;
        let bind = |handle: &AnalysisHandle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        };
        if prior.decision_player != request.player
            || bind(&prior.source)? != request.source
            || prior
                .cards
                .iter()
                .map(bind)
                .collect::<Result<Vec<_>, _>>()?
                != request.cards
            || !graph
                .battlefield
                .iter()
                .any(|row| row.handle == prior.source)
        {
            return Err(Error::InvalidObservation);
        }
        prior
            .library_top
            .iter()
            .map(bind)
            .collect::<Result<Vec<_>, _>>()?
    } else {
        if request.permitted.is_some() {
            return Err(Error::InvalidObservation);
        }
        concealed(engine, hypothesis, &request, used)?
    };
    if library_top.iter().collect::<BTreeSet<_>>().len() != library_top.len()
        || library_top.iter().any(|card| !request.cards.contains(card))
    {
        return Err(Error::InvalidHypothesis);
    }
    Ok(DiscardPlacementSelection {
        source: Some(request.source),
        cards: request.cards.to_vec(),
        library_top,
    })
}

fn concealed(
    engine: &MagicEngine,
    hypothesis: &SemanticRootHypothesis,
    request: &Request<'_>,
    used: &mut BTreeSet<u32>,
) -> Result<Vec<ObjectId>, SimulationError> {
    use SimulationError as Error;
    if let Some(guess) = hypothesis
        .concealed_discard_placements
        .get(&request.ordinal)
    {
        if guess.player != request.player || guess.library_top_slots.len() > request.cards.len() {
            return Err(Error::InvalidHypothesis);
        }
        let hand =
            engine.objects_in(engine.location(crate::state::ZoneKind::Hand, Some(request.player)));
        let definitions = hypothesis
            .hands
            .get(&request.player)
            .ok_or(Error::InvalidHypothesis)?;
        let objects = guess
            .library_top_slots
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
        used.insert(request.ordinal);
        return Ok(objects);
    }
    let seed = hypothesis
        .concealed_group_seed
        .ok_or(Error::IncompleteKnowledge)?;
    let mut salt = request.ordinal.to_le_bytes().to_vec();
    salt.extend(request.player.0.to_le_bytes());
    let mut rng =
        DeterministicRng::new_domain(b"vizier-concealed-discard-placement-v1", &salt, seed, 0);
    let mut available = request.cards.to_vec();
    let upper = u64::try_from(available.len())
        .map_err(|_| Error::WorkBudget)?
        .checked_add(1)
        .ok_or(Error::WorkBudget)?;
    let count = usize::try_from(
        rng.uniform_index(upper)
            .map_err(|_| Error::WorkBudget)?
            .result,
    )
    .map_err(|_| Error::WorkBudget)?;
    let mut chosen = Vec::with_capacity(count);
    for _ in 0..count {
        let upper = u64::try_from(available.len()).map_err(|_| Error::WorkBudget)?;
        let index = usize::try_from(
            rng.uniform_index(upper)
                .map_err(|_| Error::WorkBudget)?
                .result,
        )
        .map_err(|_| Error::WorkBudget)?;
        chosen.push(available.swap_remove(index));
    }
    Ok(chosen)
}
