use std::collections::BTreeSet;

use vizier_core::{DeterministicRng, ObjectId, RngSnapshot};

use super::EngineFault;
use super::in_flight::RandomDiscardWitness;
use crate::state::{
    DiscardCause, MagicEventKind, MagicState, ObjectRole, RegionPlacement,
    RegionRandomSelectionEvent, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

pub(super) use crate::state::RandomDiscardInstruction;

#[path = "random_discard_payment.rs"]
pub(super) mod payment;

pub(crate) trait RandomDiscardWitnessExt: Sized {
    fn select(
        instruction: &RandomDiscardInstruction,
        game: crate::state::GameInstanceId,
        region: crate::state::RegionId,
        candidates: Vec<ObjectId>,
        rng_before: RngSnapshot,
    ) -> Result<Option<Self>, EngineFault>;
    fn conditioned(
        instruction: &RandomDiscardInstruction,
        game: crate::state::GameInstanceId,
        region: crate::state::RegionId,
        candidates: Vec<ObjectId>,
        observed: Vec<ObjectId>,
        rng_before: RngSnapshot,
    ) -> Result<Self, EngineFault>;
    fn validate(
        &self,
        instruction: &RandomDiscardInstruction,
        game: crate::state::GameInstanceId,
        region: crate::state::RegionId,
        candidates: &[ObjectId],
        rng_before: RngSnapshot,
    ) -> Result<(), EngineFault>;
    fn validate_transcript(&self) -> Result<(), EngineFault>;
}

impl RandomDiscardWitnessExt for RandomDiscardWitness {
    fn select(
        instruction: &RandomDiscardInstruction,
        game: crate::state::GameInstanceId,
        region: crate::state::RegionId,
        candidates: Vec<ObjectId>,
        rng_before: RngSnapshot,
    ) -> Result<Option<Self>, EngineFault> {
        let requested =
            usize::try_from(instruction.count).map_err(|_| EngineFault::ProgramEvaluation)?;
        let selected_count = requested.min(candidates.len());
        if selected_count == 0 {
            return Ok(None);
        }
        let (selected, rng_after, draws) = select(candidates.clone(), selected_count, rng_before)?;
        Ok(Some(Self {
            player: instruction.player,
            count: instruction.count,
            cause: instruction.cause,
            event: RegionRandomSelectionEvent {
                game,
                region,
                candidates,
                selected,
                rng_before,
                rng_after,
                draws,
            },
        }))
    }

    /// Replays a recipient-visible result using an independent root's RNG.
    /// Candidate order has no game meaning for a uniform draw, so condition
    /// that order on the observed result and retain ordinary verifiable draws.
    fn conditioned(
        instruction: &RandomDiscardInstruction,
        game: crate::state::GameInstanceId,
        region: crate::state::RegionId,
        candidates: Vec<ObjectId>,
        observed: Vec<ObjectId>,
        rng_before: RngSnapshot,
    ) -> Result<Self, EngineFault> {
        let requested =
            usize::try_from(instruction.count).map_err(|_| EngineFault::InvalidInFlightChoices)?;
        let selected_count = requested.min(candidates.len());
        let selected = observed.iter().copied().collect::<BTreeSet<_>>();
        let available = candidates.iter().copied().collect::<BTreeSet<_>>();
        if selected_count == 0
            || observed.len() != selected_count
            || selected.len() != observed.len()
            || available.len() != candidates.len()
            || !selected.is_subset(&available)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut rng = DeterministicRng::from_snapshot(rng_before);
        let mut slots = (0..candidates.len()).collect::<Vec<_>>();
        let mut arranged = vec![None; candidates.len()];
        let mut draws = Vec::with_capacity(selected_count);
        for card in &observed {
            let domain =
                u64::try_from(slots.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
            let draw = rng
                .uniform_index(domain)
                .map_err(|_| EngineFault::InvalidInFlightChoices)?;
            let index =
                usize::try_from(draw.result).map_err(|_| EngineFault::InvalidInFlightChoices)?;
            arranged[slots.swap_remove(index)] = Some(*card);
            draws.push(draw);
        }
        let mut remaining = candidates
            .into_iter()
            .filter(|card| !selected.contains(card));
        for slot in slots {
            arranged[slot] = remaining.next();
        }
        let candidates = arranged
            .into_iter()
            .map(|card| card.ok_or(EngineFault::InvalidInFlightChoices))
            .collect::<Result<Vec<_>, _>>()?;
        let witness = Self {
            player: instruction.player,
            count: instruction.count,
            cause: instruction.cause,
            event: RegionRandomSelectionEvent {
                game,
                region,
                candidates,
                selected: observed,
                rng_before,
                rng_after: rng.snapshot(),
                draws,
            },
        };
        witness.validate_transcript()?;
        Ok(witness)
    }

    fn validate(
        &self,
        instruction: &RandomDiscardInstruction,
        game: crate::state::GameInstanceId,
        region: crate::state::RegionId,
        candidates: &[ObjectId],
        rng_before: RngSnapshot,
    ) -> Result<(), EngineFault> {
        let event = &self.event;
        if self.player != instruction.player
            || self.count != instruction.count
            || self.cause != instruction.cause
            || event.game != game
            || event.region != region
            || event.rng_before != rng_before
            || event.candidates.len() != candidates.len()
            || event.candidates.iter().copied().collect::<BTreeSet<_>>()
                != candidates.iter().copied().collect::<BTreeSet<_>>()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        self.validate_transcript()
    }

    fn validate_transcript(&self) -> Result<(), EngineFault> {
        let event = &self.event;
        let requested =
            usize::try_from(self.count).map_err(|_| EngineFault::InvalidInFlightChoices)?;
        let selected_count = requested.min(event.candidates.len());
        if selected_count == 0
            || event.selected.len() != selected_count
            || event
                .candidates
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
                .len()
                != event.candidates.len()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let (selected, rng_after, draws) =
            select(event.candidates.clone(), selected_count, event.rng_before)?;
        if event.selected != selected || event.rng_after != rng_after || event.draws != draws {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(())
    }
}

pub(super) fn selection_event(
    state: &MagicState,
    instruction: &RandomDiscardInstruction,
) -> Result<Option<(MagicEventKind, Vec<vizier_core::ObjectId>)>, EngineFault> {
    if instruction.count < 0
        || !super::query::active_game(state)
            .players
            .contains_key(&instruction.player)
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    let hand = super::query::location(state, ZoneKind::Hand, Some(instruction.player));
    let candidates = super::query::objects_in(state, hand).to_vec();
    let requested =
        usize::try_from(instruction.count).map_err(|_| EngineFault::ProgramEvaluation)?;
    let selected_count = requested.min(candidates.len());
    if selected_count == 0 {
        return if instruction.selection.is_some() {
            Err(EngineFault::InvalidInFlightChoices)
        } else {
            Ok(None)
        };
    }
    let witness = match &instruction.selection {
        Some(witness) => {
            witness.validate(
                instruction,
                state.active_game_id(),
                hand.region,
                &candidates,
                state.rng,
            )?;
            (**witness).clone()
        }
        None => RandomDiscardWitness::select(
            instruction,
            state.active_game_id(),
            hand.region,
            candidates,
            state.rng,
        )?
        .ok_or(EngineFault::ProgramEvaluation)?,
    };
    Ok(Some((
        MagicEventKind::RegionRandomSelection(Box::new(witness.event.clone())),
        witness.event.selected,
    )))
}

pub(super) fn zone_changes(
    state: &MagicState,
    selected: &[vizier_core::ObjectId],
    library_top: &[vizier_core::ObjectId],
    cause: DiscardCause,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let unique = library_top
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if unique.len() != library_top.len() || library_top.iter().any(|card| !selected.contains(card))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut requests = selected
        .iter()
        .copied()
        .filter(|object| !library_top.contains(object))
        .map(|object| {
            let owner = super::query::owner(state, object).ok_or(EngineFault::SpellOwner)?;
            Ok(ZoneChangeRequest::move_to(
                object,
                state.active_game_id(),
                super::query::location(state, ZoneKind::Graveyard, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(cause)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    for object in library_top.iter().rev().copied() {
        let owner = super::query::owner(state, object).ok_or(EngineFault::SpellOwner)?;
        requests.push(
            ZoneChangeRequest::move_to(
                object,
                state.active_game_id(),
                super::query::location(state, ZoneKind::Library, Some(owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(cause)),
        );
    }
    Ok(requests)
}

pub(super) fn select(
    candidates: Vec<ObjectId>,
    selected_count: usize,
    rng_before: RngSnapshot,
) -> Result<(Vec<ObjectId>, RngSnapshot, Vec<vizier_core::RngDraw>), EngineFault> {
    let mut rng = DeterministicRng::from_snapshot(rng_before);
    let mut remaining = candidates;
    let mut selected = Vec::with_capacity(selected_count);
    let mut draws = Vec::with_capacity(selected_count);
    for _ in 0..selected_count {
        let domain = u64::try_from(remaining.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        let draw = rng
            .uniform_index(domain)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let index = usize::try_from(draw.result).map_err(|_| EngineFault::ProgramEvaluation)?;
        selected.push(remaining.swap_remove(index));
        draws.push(draw);
    }
    Ok((selected, rng.snapshot(), draws))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_core::MatchId;
    use vizier_core::PlayerId;

    #[test]
    fn recipient_observation_conditions_only_candidate_order() {
        let candidates = (1..=3)
            .map(|slot| ObjectId::from_parts(slot, 1))
            .collect::<Vec<_>>();
        let observed = vec![candidates[2], candidates[0]];
        let instruction = RandomDiscardInstruction {
            player: PlayerId(1),
            count: 2,
            cause: DiscardCause::Effect,
            library_top: Vec::new(),
            selection: None,
        };
        let rng = DeterministicRng::new(MatchId([7; 16]), [7; 32], 0).snapshot();
        let witness = RandomDiscardWitness::conditioned(
            &instruction,
            crate::state::GameInstanceId::from_index(0),
            crate::state::RegionId::from_index(1),
            candidates.clone(),
            observed.clone(),
            rng,
        )
        .expect("conditioned witness");
        assert_eq!(witness.event.selected, observed);
        assert_eq!(
            witness
                .event
                .candidates
                .iter()
                .copied()
                .collect::<BTreeSet<_>>(),
            candidates.iter().copied().collect::<BTreeSet<_>>()
        );
        assert_eq!(
            witness.event.rng_after,
            select(candidates.clone(), 2, rng).unwrap().1
        );
        assert!(witness.validate_transcript().is_ok());
        assert!(
            RandomDiscardWitness::conditioned(
                &instruction,
                crate::state::GameInstanceId::from_index(0),
                crate::state::RegionId::from_index(1),
                candidates,
                vec![observed[0], observed[0]],
                rng,
            )
            .is_err()
        );
    }
}
