use super::query::RulesQuery;
use vizier_content_magic::{ResolutionPaymentCost, ResolutionPermanentSelectionDefinition};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision,
};
use crate::state::{ObjectReference, ObjectRole, StackAbilityState, StackChoices, ZoneKind};

fn selection<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
) -> Option<(PlayerId, &'a ResolutionPermanentSelectionDefinition)> {
    let engine = engine.into();
    let payment = engine
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let ResolutionPaymentCost::PerSelectedPermanent { selection, .. } = &payment.cost else {
        return None;
    };
    let player = super::triggers::resolution_trigger_player(engine, ability, payment.payer)?;
    Some((player, selection))
}

fn all_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
) -> Result<Option<(PlayerId, Vec<ObjectId>)>, EngineFault> {
    let engine = engine.into();
    let Some((player, selection)) = selection(engine, ability) else {
        return Ok(None);
    };
    Ok(Some((player, candidates(engine, ability, selection)?)))
}

pub(super) fn candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    selection: &ResolutionPermanentSelectionDefinition,
) -> Result<Vec<ObjectId>, EngineFault> {
    let engine = engine.into();
    let controller = selection
        .controller
        .map(|player| {
            super::triggers::resolution_trigger_player(engine, ability, player)
                .ok_or(EngineFault::TriggerPlayer)
        })
        .transpose()?;
    let creator = selection
        .creator
        .map(|creator| creator_reference(ability, creator))
        .transpose()?;
    let selection = super::text_words::permanent_selection(
        engine,
        &ability.source,
        ability.definition,
        selection,
    );
    let substitutions =
        super::text_words::ability_substitutions(engine, &ability.source, ability.definition);
    // One field test and one predicate test per battlefield permanent.
    let mut candidates = Vec::new();
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            engine.object(*object).map(|state| &state.role)
        else {
            continue;
        };
        if permanent.phased_out
            || controller.is_some_and(|player| engine.controller(*object) != Some(player))
            || selection
                .tapped
                .is_some_and(|required| permanent.tapped != required)
        {
            continue;
        }
        if let Some(creator) = &creator
            && !super::object_provenance::created_by(
                engine,
                &ObjectReference::Live(*object),
                creator,
            )
            .ok_or(EngineFault::InvalidInFlightChoices)?
        {
            continue;
        }
        if !matches_characteristics(engine, *object, &selection)? {
            continue;
        }
        if let Some(predicate) = &selection.object
            && !super::query::target_object_matches(
                engine,
                ability.controller,
                Some(&ability.source),
                *object,
                (
                    vizier_content_magic::TargetObjectDomain::Permanent,
                    &predicate.predicate,
                    &predicate.inputs,
                ),
                &substitutions,
            )
        {
            continue;
        }
        candidates.push(*object);
    }
    candidates.sort_unstable();
    Ok(candidates)
}

fn creator_reference(
    ability: &StackAbilityState,
    creator: vizier_content_magic::ResolutionObjectDefinition,
) -> Result<ObjectReference, EngineFault> {
    match creator {
        vizier_content_magic::ResolutionObjectDefinition::Source => Ok(ability.source.clone()),
        vizier_content_magic::ResolutionObjectDefinition::TargetGroup(group) => {
            let targets = group
                .checked_sub(1)
                .and_then(|index| ability.choices.target_groups.get(usize::from(index)))
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            let [crate::state::TargetRef::Object(object)] = targets.targets.as_slice() else {
                return Err(EngineFault::InvalidInFlightChoices);
            };
            Ok(ObjectReference::Live(*object))
        }
    }
}

fn matches_characteristics<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    selection: &ResolutionPermanentSelectionDefinition,
) -> Result<bool, EngineFault> {
    let engine = engine.into();
    if selection.card_types.is_empty()
        && selection.required_subtypes.is_empty()
        && selection.color.is_none()
        && selection.excluded_keywords.is_empty()
    {
        return Ok(true);
    }
    let characteristics = engine
        .current_characteristics(object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(selection
        .card_types
        .iter()
        .all(|card_type| characteristics.type_line.card_types.contains(card_type))
        && selection
            .required_subtypes
            .iter()
            .all(|subtype| characteristics.type_line.subtypes.contains(subtype))
        && selection
            .color
            .is_none_or(|color| characteristics.colors.contains(color))
        && selection
            .excluded_keywords
            .iter()
            .all(|keyword| !characteristics.keywords.contains(keyword)))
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
    let (_, mut candidates) = all_candidates(engine, ability).ok()??;
    let mut unique = chosen.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != chosen.len() || chosen.iter().any(|object| !candidates.contains(object)) {
        return None;
    }
    candidates.retain(|object| !chosen.contains(object));
    Some(candidates)
}

// Price the already locked selection without evaluating the ability's effects.
pub(super) fn payment_payer_matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    player: PlayerId,
    choices: &StackChoices,
) -> bool {
    let Some(ability) = engine.resolution_ability(object) else {
        return false;
    };
    if selection(engine, &ability).is_none_or(|(payer, _)| payer != player) {
        return false;
    }
    let chosen = choices
        .ordered_objects
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>();
    chosen.is_some_and(|chosen| {
        !chosen.is_empty() && current_candidates(engine, object, &chosen).is_some()
    })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> Option<MagicOutcome> {
    let (player, candidates) = match all_candidates(engine.rules_query(), ability) {
        Ok(Some(value)) => value,
        Ok(None) => return None,
        Err(error) => return Some(faulted(error)),
    };
    if candidates.is_empty() {
        return Some(engine.resolve_stack_ability_payment_outcome(
            meta,
            object,
            vizier_content_magic::ResolutionPaymentOutcome::Paid,
            StackChoices::default(),
            super::payment::ManaSourcePaymentPlan::default(),
            None,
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
    let mut chosen = chosen.to_vec();
    if let Some(selected) = selected {
        if !candidates.contains(&selected) {
            return faulted(EngineFault::InvalidInFlightChoices);
        }
        chosen.push(selected);
        candidates.retain(|candidate| *candidate != selected);
    }
    if selected.is_some() && !candidates.is_empty() {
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
                .expect("validated selection player"),
            source: object,
            expected_revision: in_flight.decision_revision,
            candidates,
        });
    }
    chosen.sort_unstable();
    let choices = StackChoices {
        ordered_objects: chosen.into_iter().map(ObjectReference::Live).collect(),
        ..StackChoices::default()
    };
    if choices.ordered_objects.is_empty() {
        return engine.resolve_stack_ability_payment_outcome(
            meta,
            object,
            vizier_content_magic::ResolutionPaymentOutcome::Paid,
            choices,
            super::payment::ManaSourcePaymentPlan::default(),
            None,
        );
    }
    if let Err(error) = in_flight.begin_payment(choices) {
        return faulted(error);
    }
    engine.in_flight = Some(in_flight.clone());
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}
