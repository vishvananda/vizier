use vizier_content_magic::{ResolutionPaymentCost, ResolutionPaymentOutcome};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::in_flight::ObjectGroupSelection;
use super::query::RulesQuery;
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
    PendingObjectChoiceDecision,
};
use crate::ObjectGroupChoiceSpec;
use crate::state::{
    DiscardCause, ObjectRole, RegionPlacement, StackAbilityState, ZoneChangeRequest, ZoneKind,
    ZoneMoveReason,
};

fn instruction(engine: RulesQuery<'_>, ability: &StackAbilityState) -> Option<(PlayerId, usize)> {
    engine.reference_object(&ability.source)?;
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let trigger = definition.trigger.as_ref()?;
    if !super::trigger_condition::resolution_holds(engine, ability, trigger) {
        return None;
    }
    let payment = definition.resolution_payment.as_ref()?;
    let ResolutionPaymentCost::DiscardCards { count } = payment.cost else {
        return None;
    };
    let player = super::triggers::resolution_trigger_player(engine, ability, payment.payer)?;
    engine.player(player)?;
    Some((player, usize::from(count)))
}

fn all_candidates(
    engine: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Option<(PlayerId, usize, Vec<ObjectId>)> {
    let (player, count) = instruction(engine, ability)?;
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    candidates.sort_unstable();
    // A card that the ability can't make the player discard is no candidate.
    if !super::forbidden_change::can_discard(engine, player) {
        candidates.clear();
    }
    Some((player, count, candidates))
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let engine = engine.into();
    let ObjectRole::StackAbility(ability) = &engine.object(object)?.role else {
        return None;
    };
    let (_, count, mut candidates) = all_candidates(engine, ability)?;
    let mut unique = chosen.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if chosen.len() >= count
        || unique.len() != chosen.len()
        || chosen.iter().any(|object| !candidates.contains(object))
    {
        return None;
    }
    candidates.retain(|object| !chosen.contains(object));
    Some(candidates)
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    if matches!(
        engine.in_flight.as_ref().map(|in_flight| &in_flight.stage),
        Some(super::in_flight::InFlightStage::DamageOrder { .. })
    ) {
        return None;
    }
    let (player, count, candidates) = all_candidates(engine.rules_query(), ability)?;
    if candidates.len() < count {
        return Some(engine.resolve_stack_ability_discard_outcome(
            meta,
            object,
            ResolutionPaymentOutcome::Declined,
            Vec::new(),
        ));
    }
    Some(engine.suspend_resolution_for_object_choice(meta, object, player, candidates))
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: Option<ObjectId>,
    chosen: &[ObjectId],
    in_flight: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    let Some(mut candidates) = current_candidates(engine.rules_query(), object, chosen) else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let Some(selected) = selected else {
        return engine.resolve_stack_ability_discard_outcome(
            meta,
            object,
            ResolutionPaymentOutcome::Declined,
            Vec::new(),
        );
    };
    if !candidates.contains(&selected) {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let mut chosen = chosen.to_vec();
    chosen.push(selected);
    let query = engine.rules_query();
    let Some(ObjectRole::StackAbility(ability)) = query.object(object).map(|object| &object.role)
    else {
        return faulted(EngineFault::StackObject);
    };
    let Some((_, count)) = instruction(query, ability) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    if chosen.len() < count {
        candidates.retain(|candidate| *candidate != selected);
        if let Err(error) = in_flight.continue_ability_object_choice(
            object,
            in_flight.decision_player,
            candidates.clone(),
            chosen,
        ) {
            return faulted(error);
        }
        engine.in_flight = Some(in_flight.clone());
        return MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
            id: in_flight.decision,
            player: in_flight.decision_player,
            authority: engine
                .decision_authority(in_flight.decision_player)
                .expect("validated discard player"),
            source: object,
            expected_revision: in_flight.decision_revision,
            candidates,
        });
    }
    pay(engine, meta, object, in_flight.decision_player, chosen)
}

/// Discard the chosen cards and go on with the resolution (rule 118.12).
pub(super) fn pay(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    player: PlayerId,
    cards: Vec<ObjectId>,
) -> MagicOutcome {
    let query = engine.rules_query();
    let requests = cards
        .into_iter()
        .map(|card| {
            ZoneChangeRequest::move_to(
                card,
                query.address().game,
                query.location(ZoneKind::Graveyard, Some(player)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost))
        })
        .collect();
    engine.resolve_stack_ability_discard_outcome(
        meta,
        object,
        ResolutionPaymentOutcome::Paid,
        requests,
    )
}

/// The discard that the resolving `object` asks for, as one answer over all
/// its cards.
pub(super) fn whole_choice(
    engine: RulesQuery<'_>,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let ObjectRole::StackAbility(ability) = &engine.object(object)?.role else {
        return None;
    };
    let (player, count, candidates) = all_candidates(engine, ability)?;
    let count = u32::try_from(count).ok()?;
    Some((
        player,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::CostPayment,
            minimum: count,
            maximum: count,
            ordered: false,
            candidates,
        },
    ))
}

/// The answer that an order question keeps (rule 616.1), from the cards that
/// were chosen one at a time.
pub(super) fn answer(
    engine: RulesQuery<'_>,
    object: ObjectId,
    chosen: &[ObjectId],
) -> Option<ObjectGroupSelection> {
    let (_, choice) = whole_choice(engine, object)?;
    Some(ObjectGroupSelection {
        choice,
        objects: chosen.to_vec(),
    })
}
