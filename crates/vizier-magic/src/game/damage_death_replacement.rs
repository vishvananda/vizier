use vizier_core::ObjectId;
use vizier_rules::ProposalKind;

use super::{EngineFault, MagicEngine};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, DAMAGED_CREATURE_DIES_EXILE_PREDICATE, DIES_EXILE_REPLACEMENT_CLASS,
    EffectKind, EffectState, MagicEventKind, MagicState, ObjectReference, ReplacementEffect,
    RulesSource, TargetRef, TypedValue, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

pub(super) fn plan_replacement(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
    duration: vizier_rules::DurationKind,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<(), EngineFault> {
    // A target that has left the battlefield is illegal on resolution (CR
    // 608.2b) and gets nothing. Disintegrate whose creature died in response
    // asked the departed object for its characteristics and faulted.
    if let TargetRef::Object(object) = *target
        && engine
            .state
            .objects()
            .get(object)
            .is_some_and(|state| matches!(state.role, crate::state::ObjectRole::Permanent(_)))
        && is_creature(engine, object)?
    {
        push_marker(engine, spell_object, spell, object, duration, plan)?;
    }
    Ok(())
}

fn push_marker(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    target: ObjectId,
    duration: vizier_rules::DurationKind,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let effect = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    plan.mutations.push(marker_event(
        engine,
        effect,
        &ObjectReference::Live(spell_object),
        spell.controller,
        spell.program,
        target,
        duration,
    ));
    Ok(())
}

fn marker_event(
    engine: &MagicEngine,
    effect: crate::state::EffectId,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    program: vizier_content_magic::ProgramId,
    target: ObjectId,
    duration: vizier_rules::DurationKind,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(EffectState {
        id: effect,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.state.next_timestamp,
        duration: super::effect_creation::effect_duration(engine, duration, source, controller),
        program,
        kind: EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::ZoneMove,
            predicate: Some(DAMAGED_CREATURE_DIES_EXILE_PREDICATE),
            priority: DIES_EXILE_REPLACEMENT_CLASS,
            remaining: None,
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    })
}

pub(super) fn replace_death_requests(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &[ZoneChangeRequest],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    match plan(state, pack, rules, requests, None)? {
        DeathPlan::Complete(requests) => Ok(requests),
        DeathPlan::Choice(_) => Err(EngineFault::DecisionRouting),
    }
}

#[derive(Debug, Clone)]
pub(super) struct DeathChoice {
    pub target: ObjectId,
    pub controller: vizier_core::PlayerId,
    pub candidates: Vec<DeathReplacement>,
}

pub(super) enum DeathPlan {
    Complete(Vec<ZoneChangeRequest>),
    Choice(DeathChoice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeathReplacement {
    Exile {
        effect: crate::state::EffectId,
        source: Option<ObjectId>,
    },
    ReturnToHand(ObjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DeathAnswer {
    pub target: ObjectId,
    pub ordinal: u32,
}

pub(super) fn plan(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &[ZoneChangeRequest],
    answers: Option<&[DeathAnswer]>,
) -> Result<DeathPlan, EngineFault> {
    let query = super::query::RulesQuery::new(state, pack, rules);
    let mut requests = requests.to_vec();
    let mut choices = Vec::new();
    for (index, request) in requests.iter_mut().enumerate() {
        if !moves_from_battlefield_to_graveyard(state, request) {
            continue;
        }
        let candidates = replacements(query, state, request.object, answers.is_some())?;
        match candidates.as_slice() {
            [] => {}
            [option] => apply(query, request, *option)?,
            [first, ..] if answers.is_none() => apply(query, request, *first)?,
            [_, _, ..] => {
                let controller = query
                    .current_controller(request.object)
                    .map_err(|_| EngineFault::Characteristics)?
                    .ok_or(EngineFault::CreatureOwner)?;
                choices.push((
                    index,
                    DeathChoice {
                        target: request.object,
                        controller,
                        candidates,
                    },
                ));
            }
        }
    }
    let apnap = query.players_in_apnap_order();
    choices.sort_by_key(|(_, choice)| apnap.iter().position(|player| *player == choice.controller));
    let mut answers = answers.unwrap_or_default().iter();
    for (index, choice) in choices {
        let Some(answer) = answers.next() else {
            return Ok(DeathPlan::Choice(choice));
        };
        if answer.target != choice.target {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let option = usize::try_from(answer.ordinal)
            .ok()
            .and_then(|ordinal| ordinal.checked_sub(1))
            .and_then(|ordinal| choice.candidates.get(ordinal))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        apply(query, &mut requests[index], *option)?;
    }
    if answers.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(DeathPlan::Complete(requests))
}

fn apply(
    query: super::query::RulesQuery<'_>,
    request: &mut ZoneChangeRequest,
    option: DeathReplacement,
) -> Result<(), EngineFault> {
    let ZoneDestination::Move { location, .. } = &mut request.destination else {
        return Err(EngineFault::ZoneChange);
    };
    *location = match option {
        DeathReplacement::Exile { .. } => query.location(ZoneKind::Exile, None),
        DeathReplacement::ReturnToHand(_) => {
            let owner = query
                .owner(request.object)
                .ok_or(EngineFault::CreatureOwner)?;
            query.location(ZoneKind::Hand, Some(owner))
        }
    };
    Ok(())
}

fn replacements(
    query: super::query::RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    offer_alternatives: bool,
) -> Result<Vec<DeathReplacement>, EngineFault> {
    let reference = ObjectReference::Live(target);
    let mut exile = Vec::new();
    let mut creature = None;
    for (id, effect) in query.effects() {
        if !query.duration_active(&effect.duration) {
            continue;
        }
        let applies = match &effect.kind {
            EffectKind::Replacement(replacement) => {
                replacement.proposal_kind == ProposalKind::ZoneMove
                    && replacement.predicate == Some(DAMAGED_CREATURE_DIES_EXILE_PREDICATE)
                    && replacement.priority == DIES_EXILE_REPLACEMENT_CLASS
                    && matches!(effect.captured.as_slice(), [TypedValue::Object(object)] if *object == reference)
            }
            EffectKind::Query(value)
                if value.kind == crate::state::RuleQueryKind::Restriction
                    && value.query
                        == super::rule_query_effect::EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING =>
            {
                let [TypedValue::Object(source)] = effect.captured.as_slice() else {
                    continue;
                };
                if !super::damage_history::matches_creature(query, source, &reference) {
                    continue;
                }
                if creature.is_none() {
                    creature = Some(if let Some(kind) = query.pack.creature_type() {
                        query
                            .current_characteristics_shared(target)
                            .map_err(|_| EngineFault::Characteristics)?
                            .type_line
                            .card_types
                            .contains(&kind)
                    } else {
                        false
                    });
                }
                creature == Some(true)
            }
            EffectKind::Continuous(_)
            | EffectKind::Prevention(_)
            | EffectKind::Query(_)
            | EffectKind::DelayedTrigger(_)
            | EffectKind::Scheduled(_) => false,
        };
        if applies {
            let source = match effect.source {
                RulesSource::Object(ObjectReference::Live(source)) => Some(source),
                RulesSource::Object(ObjectReference::LastKnown(_))
                | RulesSource::Ability(_)
                | RulesSource::Rule(_)
                | RulesSource::Format(_) => None,
            };
            exile.push((
                effect.created_at,
                id,
                DeathReplacement::Exile { effect: id, source },
            ));
        }
    }
    exile.sort_by_key(|(created, id, _)| (*created, *id));
    let mut candidates = exile
        .into_iter()
        .map(|(_, _, replacement)| replacement)
        .collect::<Vec<_>>();
    if offer_alternatives || candidates.is_empty() {
        candidates.extend(
            super::enchanted_creature_return_hand::matching_sources(query, state, target)?
                .into_iter()
                .map(DeathReplacement::ReturnToHand),
        );
    }
    Ok(candidates)
}

fn is_creature(engine: &MagicEngine, target: ObjectId) -> Result<bool, EngineFault> {
    let Some(creature) = engine.pack.creature_type() else {
        return Ok(false);
    };
    let current = engine
        .current_characteristics(target)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(current.type_line.card_types.contains(&creature))
}

pub(super) fn moves_from_battlefield_to_graveyard(
    state: &MagicState,
    request: &ZoneChangeRequest,
) -> bool {
    let Some(object) = state.objects().get(request.object) else {
        return false;
    };
    let root = super::query::active_game(state);
    let Some(source) = root.regions.get(object.location.region) else {
        return false;
    };
    let ZoneDestination::Move { location, .. } = request.destination else {
        return false;
    };
    let Some(destination) = root.regions.get(location.region) else {
        return false;
    };
    source.kind == ZoneKind::Battlefield && destination.kind == ZoneKind::Graveyard
}
