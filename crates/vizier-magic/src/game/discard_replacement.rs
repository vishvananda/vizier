use crate::game::random_discard::RandomDiscardWitnessExt as _;
use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject};
use super::query::RulesQuery;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{
    DiscardCause, ObjectReference, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneDestination,
    ZoneKind, ZoneMoveReason,
};

pub(super) enum DiscardReplacementPlan {
    Complete(Box<BoundaryPlan>),
    Choice {
        player: PlayerId,
        source: ObjectId,
        cards: Vec<ObjectId>,
        random_witnesses: Vec<super::in_flight::RandomDiscardWitness>,
    },
}

pub(super) fn plan(
    engine: &MagicEngine,
    plan: BoundaryPlan,
) -> Result<DiscardReplacementPlan, EngineFault> {
    plan_with_placement_players(engine, plan, |_| {})
}

/// Identify consumed placement subjects through the same validating planner.
pub(super) fn plan_with_placement_players(
    engine: &MagicEngine,
    mut plan: BoundaryPlan,
    mut record_player: impl FnMut(PlayerId),
) -> Result<DiscardReplacementPlan, EngineFault> {
    let query = engine.rules_query();
    if engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.address != query.address())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let selections = engine
        .in_flight
        .as_ref()
        .map(|in_flight| in_flight.discard_placement_selections.as_slice())
        .unwrap_or_default();
    let witnesses = engine
        .in_flight
        .as_ref()
        .map(|in_flight| in_flight.random_discard_witnesses.clone())
        .unwrap_or_default();
    // Only these batches and random instructions consume discard choices.
    // Keep scope and unused-answer refusals even when no hand snapshot or
    // replacement query is needed.
    if plan.random_discards.is_empty()
        && !plan
            .before_zone_change_batches
            .iter()
            .chain(&plan.zone_change_batches)
            .flatten()
            .any(|request| request.reason == ZoneMoveReason::Discard(DiscardCause::Effect))
    {
        if !selections.is_empty() || !witnesses.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        return Ok(DiscardReplacementPlan::Complete(Box::new(plan)));
    }
    let mut planner = Planner::new(
        query,
        selections,
        witnesses,
        engine.state.rng,
        &mut record_player,
    );
    for batch in &mut plan.before_zone_change_batches {
        if let Some(choice) = planner.apply_batch(batch)? {
            return Ok(choice);
        }
    }
    for instruction in &mut plan.random_discards {
        if let Some(choice) = planner.apply_random(instruction)? {
            return Ok(choice);
        }
    }
    for batch in &mut plan.zone_change_batches {
        if let Some(choice) = planner.apply_batch(batch)? {
            return Ok(choice);
        }
    }
    if planner.selection_index != selections.len()
        || planner.witness_index != planner.witnesses.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(DiscardReplacementPlan::Complete(Box::new(plan)))
}

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    player: PlayerId,
    source: ObjectId,
    cards: Vec<ObjectId>,
) -> MagicOutcome {
    suspend_with_witnesses(engine, meta, player, source, cards, Vec::new())
}

pub(super) fn suspend_with_witnesses(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    player: PlayerId,
    source: ObjectId,
    cards: Vec<ObjectId>,
    random_witnesses: Vec<super::in_flight::RandomDiscardWitness>,
) -> MagicOutcome {
    let in_flight = match engine.in_flight.take() {
        Some(mut value) => {
            if let Err(error) =
                value.continue_discard_placement_choice(player, Some(source), cards.clone())
            {
                engine.in_flight = Some(value);
                return faulted(error);
            }
            value.random_discard_witnesses = random_witnesses;
            value.refresh_hash();
            value
        }
        None => match InFlightAction::for_discard_placement_choice(
            &engine.state,
            meta,
            player,
            InFlightSubject::TurnBoundary,
            Some(source),
            cards,
        ) {
            Ok(mut value) => {
                value.random_discard_witnesses = random_witnesses;
                value.refresh_hash();
                value
            }
            Err(error) => return faulted(error),
        },
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedDiscardPlacement(
        engine
            .pending_discard_placement_decision()
            .expect("stored discard placement projects"),
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseDiscardPlacement {
        decision_id,
        decision_revision,
        ref library_top,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, stored) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    let stored = stored.clone();
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let super::in_flight::InFlightStage::DiscardPlacementChoice { source, cards } =
        &in_flight.stage
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let context_matches = source.is_some_and(|source| {
        discard_source(engine.rules_query(), meta.player) == Ok(Some(source))
            && cards
                .iter()
                .all(|card| card_in_hand(engine.rules_query(), meta.player, *card))
    });
    if !context_matches
        || !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
        || (in_flight.evaluation.is_some() && engine.validate_in_flight().is_err())
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated discard placement");
    let direct_spell = match cursor.subject {
        InFlightSubject::ResolutionSpell(spell)
            if matches!(stored.command, MagicCommand::Concede) =>
        {
            Some(spell)
        }
        _ => None,
    };
    let previous = direct_spell.map(|_| cursor.clone());
    // The stage and fence were validated above. A duplicate or unoffered
    // card is an illegal answer. Keep the decision available for a retry.
    if cursor
        .select_discard_placement(library_top.clone())
        .is_err()
    {
        engine.in_flight = Some(cursor);
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    engine.in_flight = Some(cursor);
    // Later choices and work yields retain the originating command's record.
    let outcome = super::resolution_evaluation::resume_placement(engine, stored.meta)
        .or_else(|| super::chosen_hand_discard::resume_discard_placement(engine, stored.meta))
        .or_else(|| direct_spell.map(|spell| engine.resolve_top(stored.meta, spell)))
        .unwrap_or_else(|| engine.execute(stored.meta, &stored.command));
    if outcome.refused()
        && let Some(previous) = previous
    {
        engine.in_flight = Some(previous);
        return outcome;
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    if engine.in_flight.as_ref().is_some_and(|in_flight| {
        matches!(
            in_flight.stage,
            super::in_flight::InFlightStage::DiscardPlacementChoice { .. }
        )
    }) {
        engine.in_flight.take()
    } else {
        None
    }
}

struct Planner<'a> {
    query: RulesQuery<'a>,
    selections: &'a [super::in_flight::DiscardPlacementSelection],
    selection_index: usize,
    record_player: &'a mut dyn FnMut(PlayerId),
    witnesses: Vec<super::in_flight::RandomDiscardWitness>,
    witness_index: usize,
    rng: vizier_core::RngSnapshot,
    virtual_hands: BTreeMap<PlayerId, Vec<ObjectId>>,
}

impl<'a> Planner<'a> {
    fn new(
        query: RulesQuery<'a>,
        selections: &'a [super::in_flight::DiscardPlacementSelection],
        witnesses: Vec<super::in_flight::RandomDiscardWitness>,
        rng: vizier_core::RngSnapshot,
        record_player: &'a mut dyn FnMut(PlayerId),
    ) -> Self {
        let virtual_hands = query
            .participating_players_iter()
            .map(|player| {
                let hand = query.location(ZoneKind::Hand, Some(player));
                (player, query.objects_in(hand).to_vec())
            })
            .collect();
        Self {
            query,
            selections,
            selection_index: 0,
            record_player,
            witnesses,
            witness_index: 0,
            rng,
            virtual_hands,
        }
    }

    fn apply_batch(
        &mut self,
        batch: &mut Vec<ZoneChangeRequest>,
    ) -> Result<Option<DiscardReplacementPlan>, EngineFault> {
        for player in self.query.players_in_apnap_order_iter() {
            let hand = self.query.location(ZoneKind::Hand, Some(player));
            let cards = batch
                .iter()
                .filter(|request| {
                    request.reason == ZoneMoveReason::Discard(DiscardCause::Effect)
                        && self
                            .query
                            .object(request.object)
                            .is_some_and(|object| object.location == hand)
                        && moves_to_owner_graveyard(self.query, request)
                })
                .map(|request| request.object)
                .collect::<Vec<_>>();
            if cards.is_empty() {
                continue;
            }
            if let Some(source) = discard_source(self.query, player)? {
                let Some(library_top) = self.placement(player, source, &cards)? else {
                    return Ok(Some(self.choice(player, source, cards)?));
                };
                rewrite_batch(self.query, batch, &library_top)?;
            }
            remove_from_virtual_hand(&mut self.virtual_hands, player, &cards);
        }
        // A card that any request moves cannot be selected at random later.
        let moved = batch
            .iter()
            .map(|request| request.object)
            .collect::<Vec<_>>();
        for player in self.query.players_in_apnap_order_iter() {
            remove_from_virtual_hand(&mut self.virtual_hands, player, &moved);
        }
        Ok(None)
    }

    fn apply_random(
        &mut self,
        instruction: &mut super::random_discard::RandomDiscardInstruction,
    ) -> Result<Option<DiscardReplacementPlan>, EngineFault> {
        let candidates = self
            .virtual_hands
            .get(&instruction.player)
            .cloned()
            .ok_or(EngineFault::DrawPlayer)?;
        let hand = self
            .query
            .location(ZoneKind::Hand, Some(instruction.player));
        let Some(witness) = self.random_witness(instruction, candidates)? else {
            return Ok(None);
        };
        witness.validate(
            instruction,
            self.query.address().game,
            hand.region,
            self.virtual_hands
                .get(&instruction.player)
                .ok_or(EngineFault::DrawPlayer)?,
            self.rng,
        )?;
        self.rng = witness.event.rng_after;
        let cards = witness.event.selected.clone();
        instruction.selection = Some(Box::new(witness));
        if instruction.cause == DiscardCause::Effect
            && let Some(source) = discard_source(self.query, instruction.player)?
        {
            let Some(library_top) = self.placement(instruction.player, source, &cards)? else {
                return Ok(Some(self.choice(instruction.player, source, cards)?));
            };
            instruction.library_top = library_top;
        }
        remove_from_virtual_hand(&mut self.virtual_hands, instruction.player, &cards);
        Ok(None)
    }

    fn random_witness(
        &mut self,
        instruction: &super::random_discard::RandomDiscardInstruction,
        candidates: Vec<ObjectId>,
    ) -> Result<Option<super::in_flight::RandomDiscardWitness>, EngineFault> {
        let hand = self
            .query
            .location(ZoneKind::Hand, Some(instruction.player));
        let witness = if let Some(stored) = self.witnesses.get(self.witness_index) {
            stored.clone()
        } else {
            let Some(witness) = super::in_flight::RandomDiscardWitness::select(
                instruction,
                self.query.address().game,
                hand.region,
                candidates,
                self.rng,
            )?
            else {
                return Ok(None);
            };
            self.witnesses.push(witness.clone());
            witness
        };
        self.witness_index += 1;
        Ok(Some(witness))
    }

    fn choice(
        &self,
        player: PlayerId,
        source: ObjectId,
        cards: Vec<ObjectId>,
    ) -> Result<DiscardReplacementPlan, EngineFault> {
        if self.selection_index != self.selections.len()
            || self.witness_index != self.witnesses.len()
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        Ok(DiscardReplacementPlan::Choice {
            player,
            source,
            cards,
            random_witnesses: self.witnesses.clone(),
        })
    }

    fn placement(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        cards: &[ObjectId],
    ) -> Result<Option<Vec<ObjectId>>, EngineFault> {
        let Some(selection) = self.selections.get(self.selection_index) else {
            return Ok(None);
        };
        if selection.source != Some(source) || selection.cards != cards {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let unique = selection
            .library_top
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        if unique.len() != selection.library_top.len()
            || selection
                .library_top
                .iter()
                .any(|card| !cards.contains(card))
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        (self.record_player)(player);
        self.selection_index = self
            .selection_index
            .checked_add(1)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        Ok(Some(selection.library_top.clone()))
    }
}

pub(super) fn discard_source<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
) -> Result<Option<ObjectId>, EngineFault> {
    let engine = engine.into();
    Ok(engine
        .live_static_restrictions()?
        .iter()
        .filter(|restriction| {
            restriction.restriction == StaticRestriction::EffectDiscardMayTopdeck
                && engine.controller(restriction.source) == Some(player)
        })
        .map(|restriction| restriction.source)
        .min())
}

fn rewrite_batch(
    engine: RulesQuery<'_>,
    batch: &mut Vec<ZoneChangeRequest>,
    library_top: &[ObjectId],
) -> Result<(), EngineFault> {
    let mut top_requests = Vec::new();
    for card in library_top.iter().rev() {
        let index = batch
            .iter()
            .position(|request| request.object == *card)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let mut request = batch.remove(index);
        let owner = engine.owner(*card).ok_or(EngineFault::SpellOwner)?;
        let ZoneDestination::Move {
            location,
            placement,
            ..
        } = &mut request.destination
        else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        *location = engine.location(ZoneKind::Library, Some(owner));
        *placement = RegionPlacement::Top;
        top_requests.push(request);
    }
    batch.extend(top_requests);
    Ok(())
}

fn moves_to_owner_graveyard(engine: RulesQuery<'_>, request: &ZoneChangeRequest) -> bool {
    let Some(owner) = engine.owner(request.object) else {
        return false;
    };
    matches!(
        &request.destination,
        ZoneDestination::Move { game, location, .. }
            if *game == engine.address().game
                && *location == engine.location(ZoneKind::Graveyard, Some(owner))
    )
}

pub(super) fn card_in_hand<'a>(
    engine: impl Into<RulesQuery<'a>>,
    player: PlayerId,
    card: ObjectId,
) -> bool {
    let engine = engine.into();
    engine.object(card).is_some_and(|object| {
        !object.is_token() && object.location == engine.location(ZoneKind::Hand, Some(player))
    })
}

pub(super) fn request<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: &ObjectReference,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let engine = engine.into();
    let ObjectReference::Live(object) = object else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let owner = engine.owner(*object).ok_or(EngineFault::SpellOwner)?;
    if !card_in_hand(engine, owner, *object) {
        return Ok(None);
    }
    Ok(Some(
        ZoneChangeRequest::move_to(
            *object,
            engine.address().game,
            engine.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
        .with_reason(ZoneMoveReason::Discard(DiscardCause::Effect)),
    ))
}

fn remove_from_virtual_hand(
    hands: &mut BTreeMap<PlayerId, Vec<ObjectId>>,
    player: PlayerId,
    cards: &[ObjectId],
) {
    if let Some(hand) = hands.get_mut(&player) {
        hand.retain(|card| !cards.contains(card));
    }
}
