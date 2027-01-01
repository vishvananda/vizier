//! Replacements of a death (rules 614 and 616.1). Where the replacements of
//! one death would have different outcomes, the controller of the dying
//! permanent chooses one. One choice is enough (rule 616.1f): each of them
//! moves the permanent elsewhere than a graveyard, so the event is no death
//! any more, and no rule of the game replaces the move that results.

mod exile_return;
pub(super) use exile_return::{registrations, valid as valid_exile_return};

use vizier_core::ObjectId;
use vizier_rules::ProposalKind;

use super::{EngineFault, MagicEngine};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, DAMAGED_CREATURE_DIES_EXILE_PREDICATE, DIES_EXILE_REPLACEMENT_CLASS,
    EffectKind, EffectState, MagicEventKind, MagicState, ObjectReference, RegionPlacement,
    ReplacementEffect, RulesSource, TargetRef, TypedValue, ZoneChangeContext, ZoneChangeRequest,
    ZoneDestination, ZoneKind,
};

pub(super) fn plan_replacement(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
    duration: vizier_rules::DurationKind,
    plan: &mut super::resolve::SpellResolutionPlan,
) -> Result<(), EngineFault> {
    if let Some(object) = marked_permanent(engine, target)? {
        push_marker(engine, spell_object, spell, object, duration, plan)?;
    }
    Ok(())
}

/// The same replacement, created by a resolving ability. Its source is the
/// ability's source as the ability knows it (rule 113.7a).
pub(super) fn ability_replacement(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<crate::state::EffectId>,
    ability: &crate::state::StackAbilityState,
    target: &TargetRef,
    duration: vizier_rules::DurationKind,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let Some(object) = marked_permanent(engine, target)? else {
        return Ok(None);
    };
    let effect = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    Ok(Some(marker_event(
        engine,
        effect,
        &ability.source,
        ability.controller,
        ability.program,
        object,
        duration,
    )))
}

/// The permanent whose death the replacement covers. A creature and a
/// planeswalker die (rule 700.4); "that creature or planeswalker" and "that
/// permanent" name either one. Wording for creatures alone guards the action.
fn marked_permanent(
    engine: &MagicEngine,
    target: &TargetRef,
) -> Result<Option<ObjectId>, EngineFault> {
    // A target that has left the battlefield is illegal on resolution (CR
    // 608.2b) and gets nothing. Disintegrate whose creature died in response
    // asked the departed object for its characteristics and faulted.
    if let TargetRef::Object(object) = *target
        && engine
            .state
            .objects()
            .get(object)
            .is_some_and(|state| matches!(state.role, crate::state::ObjectRole::Permanent(_)))
        && can_die(engine, object)?
    {
        return Ok(Some(object));
    }
    Ok(None)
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
    MagicEventKind::EffectCreated(Box::new(EffectState {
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
    }))
}

pub(super) fn replace_death_requests<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &'a [ZoneChangeRequest],
) -> Result<std::borrow::Cow<'a, [ZoneChangeRequest]>, EngineFault> {
    match plan_cow(state, pack, rules, requests, None)? {
        DeathPlanCow::Complete(requests) => Ok(requests),
        DeathPlanCow::Choice(_) => Err(EngineFault::DecisionRouting),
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

enum DeathPlanCow<'a> {
    Complete(std::borrow::Cow<'a, [ZoneChangeRequest]>),
    Choice(DeathChoice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeathReplacement {
    Exile {
        effect: crate::state::EffectId,
        source: Option<ObjectId>,
    },
    ReturnToHand(ObjectId),
    /// The finality counters of the permanent that would die (CR 122.1h).
    FinalityCounter(ObjectId),
    /// A static ability of this source that exiles what would go to a
    /// graveyard.
    GraveyardExile(ObjectId, Option<vizier_content_magic::AbilityDefId>),
    /// The permanent's own move to its owner's library instead of dying.
    Library {
        source: ObjectId,
        bottom: bool,
    },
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
    match plan_cow(state, pack, rules, requests, answers)? {
        DeathPlanCow::Complete(requests) => Ok(DeathPlan::Complete(requests.into_owned())),
        DeathPlanCow::Choice(choice) => Ok(DeathPlan::Choice(choice)),
    }
}

fn plan_cow<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &'a [ZoneChangeRequest],
    answers: Option<&[DeathAnswer]>,
) -> Result<DeathPlanCow<'a>, EngineFault> {
    if answers.is_none_or(<[DeathAnswer]>::is_empty)
        && !requests
            .iter()
            .any(|request| moves_from_battlefield_to_graveyard(state, request))
    {
        return Ok(DeathPlanCow::Complete(std::borrow::Cow::Borrowed(requests)));
    }
    plan_cow_slow(state, pack, rules, requests, answers)
}

#[cold]
#[inline(never)]
fn plan_cow_slow<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    requests: &'a [ZoneChangeRequest],
    answers: Option<&[DeathAnswer]>,
) -> Result<DeathPlanCow<'a>, EngineFault> {
    let query = super::query::RulesQuery::new(state, pack, rules);
    let mut out = std::borrow::Cow::Borrowed(requests);
    let mut choices = Vec::new();
    // A transition applies these itself where nothing else competes. One
    // derivation of the battlefield rules serves every permanent here.
    let mut exiles = crate::state::DyingExiles::default();
    for index in 0..out.len() {
        if !moves_from_battlefield_to_graveyard(state, &out[index]) {
            continue;
        }
        let object = out[index].object;
        let candidates = replacements(query, state, object, answers.is_some(), &mut exiles)?;
        match candidates.as_slice() {
            [] => {}
            [option] => apply(query, state, &mut exiles, &mut out.to_mut()[index], *option)?,
            [first, ..] if answers.is_none() => {
                apply(query, state, &mut exiles, &mut out.to_mut()[index], *first)?;
            }
            [_, _, ..] => {
                let controller = query
                    .current_controller(object)
                    .map_err(|_| EngineFault::Characteristics)?
                    .ok_or(EngineFault::CreatureOwner)?;
                choices.push((
                    index,
                    DeathChoice {
                        target: object,
                        controller,
                        candidates,
                    },
                ));
            }
        }
    }
    if choices.len() > 1 {
        let apnap = query.players_in_apnap_order();
        choices.sort_by_key(|(_, choice)| {
            apnap.iter().position(|player| *player == choice.controller)
        });
    }
    let mut answers = answers.unwrap_or_default().iter();
    for (index, choice) in choices {
        let Some(answer) = answers.next() else {
            return Ok(DeathPlanCow::Choice(choice));
        };
        if answer.target != choice.target {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let option = usize::try_from(answer.ordinal)
            .ok()
            .and_then(|ordinal| ordinal.checked_sub(1))
            .and_then(|ordinal| choice.candidates.get(ordinal))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        apply(query, state, &mut exiles, &mut out.to_mut()[index], *option)?;
    }
    if answers.next().is_some() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(DeathPlanCow::Complete(out))
}

fn apply(
    query: super::query::RulesQuery<'_>,
    state: &MagicState,
    exiles: &mut crate::state::DyingExiles,
    request: &mut ZoneChangeRequest,
    option: DeathReplacement,
) -> Result<(), EngineFault> {
    let ZoneDestination::Move {
        location,
        placement,
        counters,
        ..
    } = &mut request.destination
    else {
        return Err(EngineFault::ZoneChange);
    };
    // A static exile can state counters of the arrival (rule 122.6).
    if let DeathReplacement::GraveyardExile(source, _) = option {
        let context = ZoneChangeContext {
            catalog: query.pack.catalog(),
            characteristic_rules: query.characteristic_rules,
        };
        if let Some(arrival) = exiles
            .sources(state, &context, request.object)
            .map_err(|_| EngineFault::ZoneChange)?
            .into_iter()
            .find(|exile| exile.source == source)
            .and_then(|exile| exile.counters)
        {
            *counters = arrival;
        }
    }
    let owner = || {
        query
            .owner(request.object)
            .ok_or(EngineFault::CreatureOwner)
    };
    *location = match option {
        DeathReplacement::Exile { .. }
        | DeathReplacement::FinalityCounter(_)
        | DeathReplacement::GraveyardExile(..) => query.location(ZoneKind::Exile, None),
        DeathReplacement::ReturnToHand(_) => query.location(ZoneKind::Hand, Some(owner()?)),
        DeathReplacement::Library { bottom, .. } => {
            *placement = if bottom {
                RegionPlacement::Bottom
            } else {
                RegionPlacement::Top
            };
            query.location(ZoneKind::Library, Some(owner()?))
        }
    };
    // Rule 607.2b: the card that a replacement exiled is on the record of
    // the source of that replacement.
    if let DeathReplacement::Exile { effect, .. } = option
        && query.effect(effect).is_some_and(exile_return::is_rule)
    {
        request.exile_body = Some(crate::state::ExileBody::DelayedReturn(effect));
        return Ok(());
    }
    if let DeathReplacement::Exile {
        source: Some(source),
        ..
    } = option
    {
        request.exiled_with =
            super::exile_record::reading_card(state, query.pack.catalog(), source);
    }
    if let DeathReplacement::GraveyardExile(source, body) = option {
        request.exile_body = body.map(|ability| crate::state::ExileBody::Static(source, ability));
        request.exiled_with =
            super::exile_record::reading_card(state, query.pack.catalog(), source);
    }
    Ok(())
}

/// The effect of the turn that exiles every card of this owner instead of
/// putting it into a graveyard.
fn owner_exile(
    query: super::query::RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
) -> Result<Option<DeathReplacement>, EngineFault> {
    let object = state
        .objects()
        .get(target)
        .ok_or(EngineFault::CreatureOwner)?;
    if !crate::state::is_card_object(object) {
        return Ok(None);
    }
    let owner = query.owner(target).ok_or(EngineFault::CreatureOwner)?;
    Ok(query.effects().find_map(|(id, effect)| {
        let EffectKind::Query(rule) = &effect.kind else {
            return None;
        };
        if rule.query != super::rule_query_effect::EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD
            || !matches!(effect.captured.as_slice(), [TypedValue::Player(player)] if *player == owner)
        {
            return None;
        }
        let source = match effect.source {
            RulesSource::Object(ObjectReference::Live(source)) => Some(source),
            RulesSource::Object(ObjectReference::LastKnown(_))
            | RulesSource::Ability(_)
            | RulesSource::Rule(_)
            | RulesSource::Format(_) => None,
        };
        Some(DeathReplacement::Exile { effect: id, source })
    }))
}

/// What differs between two exiles of one death: the body that happens, with
/// its source, and the object that records the card.
#[derive(PartialEq, Eq)]
struct ExileOutcome {
    delayed: bool,
    counters: Option<crate::state::CounterBag>,
    body: Option<(ObjectId, vizier_content_magic::AbilityDefId)>,
    record: Option<ObjectId>,
}

/// Add each static exile whose outcome no candidate has. Rules with the same
/// outcome need no choice between them (rule 616.1). A marker and the
/// finality counters exile with no body. Only an effect whose source reads the
/// cards that it exiled leaves a record (rule 607.2b).
fn static_exiles(
    query: super::query::RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    exiles: &mut crate::state::DyingExiles,
    candidates: &mut Vec<DeathReplacement>,
) -> Result<(), EngineFault> {
    let context = ZoneChangeContext {
        catalog: query.pack.catalog(),
        characteristic_rules: query.characteristic_rules,
    };
    let mut outcomes = candidates
        .iter()
        .map(|candidate| ExileOutcome {
            delayed: matches!(candidate, DeathReplacement::Exile { effect, .. }
                if query.effect(*effect).is_some_and(exile_return::is_rule)),
            counters: None,
            body: None,
            record: match candidate {
                DeathReplacement::Exile {
                    source: Some(source),
                    ..
                } => super::exile_record::reading_card(state, query.pack.catalog(), *source),
                DeathReplacement::Exile { source: None, .. }
                | DeathReplacement::FinalityCounter(_)
                | DeathReplacement::GraveyardExile(..)
                | DeathReplacement::Library { .. }
                | DeathReplacement::ReturnToHand(_) => None,
            },
        })
        .collect::<Vec<_>>();
    for exile in exiles
        .sources(state, &context, target)
        .map_err(|_| EngineFault::ZoneChange)?
    {
        let outcome = ExileOutcome {
            delayed: false,
            counters: exile.counters.clone(),
            body: exile.body.map(|ability| (exile.source, ability)),
            record: super::exile_record::reading_card(state, query.pack.catalog(), exile.source),
        };
        // A static option names its source, so one source is offered once.
        let offered = candidates.iter().any(|candidate| {
            matches!(candidate, DeathReplacement::GraveyardExile(source, _) if *source == exile.source)
        });
        if !offered && !outcomes.contains(&outcome) {
            outcomes.push(outcome);
            candidates.push(DeathReplacement::GraveyardExile(exile.source, exile.body));
        }
    }
    Ok(())
}

fn replacements(
    query: super::query::RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    offer_alternatives: bool,
    exiles: &mut crate::state::DyingExiles,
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
                    creature = Some(is_current_creature(query, target)?);
                }
                creature == Some(true)
            }
            EffectKind::Query(value)
                if value.kind == crate::state::RuleQueryKind::Restriction
                    && value.query
                        == super::rule_query_effect::EXILE_DAMAGED_PERMANENTS_INSTEAD_OF_DYING =>
            {
                let [TypedValue::Object(source)] = effect.captured.as_slice() else {
                    continue;
                };
                super::turn_history::damaged_this_turn(query, Some(source), &reference)
            }
            EffectKind::Query(_) if exile_return::is_rule(effect) => {
                let [TypedValue::Player(player)] = effect.captured.as_slice() else {
                    return Err(EngineFault::InvalidResolutionEffect);
                };
                query
                    .current_controller(target)
                    .map_err(|_| EngineFault::Characteristics)?
                    == Some(*player)
            }
            EffectKind::Query(value)
                if value.kind == crate::state::RuleQueryKind::Restriction
                    && (value.query == super::rule_query_effect::EXILE_DYING_CREATURES
                        || value.query
                            == super::rule_query_effect::EXILE_DYING_OPPOSING_CREATURES) =>
            {
                let [TypedValue::Player(player)] = effect.captured.as_slice() else {
                    continue;
                };
                if creature.is_none() {
                    creature = Some(is_current_creature(query, target)?);
                }
                let opposing = value.query
                    != super::rule_query_effect::EXILE_DYING_OPPOSING_CREATURES
                    || query
                        .current_controller(target)
                        .map_err(|_| EngineFault::Characteristics)?
                        .is_some_and(|controller| {
                            super::query::players_are_opponents(state, *player, controller)
                        });
                creature == Some(true) && opposing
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
    if super::counter_replacement::has(query, target, vizier_content_magic::CounterKind::Finality) {
        candidates.push(DeathReplacement::FinalityCounter(target));
    }
    if !offer_alternatives && !candidates.is_empty() {
        return Ok(candidates);
    }
    let returns = super::enchanted_creature_return_hand::matching_sources(query, state, target)?;
    let library = if offer_alternatives {
        library_end(query, target)?
    } else {
        None
    };
    if offer_alternatives {
        let marked = !candidates.is_empty();
        if !marked
            || candidates.iter().all(|candidate| {
                matches!(candidate, DeathReplacement::Exile { effect, .. }
                if query.effect(*effect).is_some_and(exile_return::is_rule))
            })
        {
            candidates.extend(owner_exile(query, state, target)?);
        }
        static_exiles(query, state, target, exiles, &mut candidates)?;
        // One exile alone is no choice: the transition applies it.
        if !marked && candidates.len() == 1 && library.is_none() && returns.is_empty() {
            candidates.clear();
        }
    }
    candidates.extend(library.map(|bottom| DeathReplacement::Library {
        source: target,
        bottom,
    }));
    candidates.extend(returns.into_iter().map(DeathReplacement::ReturnToHand));
    Ok(candidates)
}

fn library_end(
    query: super::query::RulesQuery<'_>,
    target: ObjectId,
) -> Result<Option<bool>, EngineFault> {
    if !query.pack.catalog().programs.replaces_graveyard_moves() {
        return Ok(None);
    }
    let current = query
        .current_characteristics_shared(target)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(
        super::graveyard_exile_rule::dying_to_library(query.pack.catalog(), &current).or_else(
            || {
                super::graveyard_exile_rule::source_to_library_shuffled(
                    query.pack.catalog(),
                    &current,
                )
                .then_some(true)
            },
        ),
    )
}

fn is_current_creature(
    query: super::query::RulesQuery<'_>,
    target: ObjectId,
) -> Result<bool, EngineFault> {
    let Some(kind) = query.pack.creature_type() else {
        return Ok(false);
    };
    Ok(query
        .current_characteristics_shared(target)
        .map_err(|_| EngineFault::Characteristics)?
        .type_line
        .card_types
        .contains(&kind))
}

fn can_die(engine: &MagicEngine, target: ObjectId) -> Result<bool, EngineFault> {
    let current = engine
        .current_characteristics(target)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(
        [engine.pack.creature_type(), engine.pack.planeswalker_type()]
            .into_iter()
            .flatten()
            .any(|kind| current.type_line.card_types.contains(&kind)),
    )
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
