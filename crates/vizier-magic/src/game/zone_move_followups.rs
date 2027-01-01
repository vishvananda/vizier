use vizier_core::{ObjectId, PlayerId};

use super::command::{ConditionalZoneMoveFollowup, ConditionalZoneMovePlan};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::{EngineFault, MagicEngine};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, RulesSource, TargetRef, TypedValue, ZoneKind,
};

pub(super) struct RelocationPlan<'a> {
    pub source: ObjectReference,
    pub program: vizier_content_magic::ProgramId,
    pub target: &'a TargetRef,
    pub destination: crate::state::ObjectLocation,
    pub controller: vizier_core::PlayerId,
    pub followups: &'a super::evaluator::RelocationEffects,
    /// The effects that begin with this arrival.
    pub arrivals: &'a [EffectState],
}

pub(super) fn plan(
    engine: &MagicEngine,
    relocation: &RelocationPlan<'_>,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
) -> Result<Option<ConditionalZoneMovePlan>, EngineFault> {
    if relocation.followups.unearth.is_some() {
        let TargetRef::Object(source) = relocation.target else {
            return Ok(None);
        };
        let Some(object) = engine.state.objects().get(*source) else {
            return Ok(None);
        };
        if engine.owner(*source) != Some(relocation.controller)
            || object.location != engine.location(ZoneKind::Graveyard, Some(relocation.controller))
        {
            return Ok(None);
        }
    }
    let granted_ability = relocation
        .followups
        .granted
        .map(|(source_ability, ordinal)| {
            engine
                .pack
                .catalog()
                .ability(source_ability)
                .and_then(|source| {
                    engine
                        .pack
                        .catalog()
                        .ability_on_owner(source.owner, ordinal)
                })
                .ok_or(EngineFault::AbilityDefinition)
        })
        .transpose()?;
    if relocation.followups.attacking.is_some() {
        let crate::state::TargetRef::Object(source) = relocation.target else {
            return Ok(None);
        };
        // The card can come from any zone. A permanent is not put onto the
        // battlefield again (rule 508.4).
        if engine
            .state
            .objects()
            .get(*source)
            .is_none_or(|object| object.location == engine.location(ZoneKind::Battlefield, None))
        {
            return Ok(None);
        }
    }
    let now = engine.rules_query().next_timestamp();
    let request =
        super::entry_effects::with_arrivals(engine.rules_query(), relocation.arrivals, |query| {
            super::zone_move::plan_with_tapped(
                query,
                relocation.target,
                relocation.destination,
                relocation.controller,
                relocation.followups.tapped
                    || relocation.followups.attacking.is_some()
                    || relocation.followups.chooses_attacked,
            )
        })?;
    let Some(mut request) = request else {
        return Ok(None);
    };
    super::entry_effects::entering_at(&mut request, now);
    // "With counters" is part of entry, so ETB observations and entry
    // replacements see the complete successor. Keep the shared counter math.
    if let Some((counter, amount)) = relocation.followups.counter_change {
        add_entry_counters(&mut request, counter, amount)?;
    }
    let continuous_effect = granted_ability
        .map(|_| effect_ids.next().ok_or(EngineFault::EffectIdentity))
        .transpose()?;
    let replacement_effect = relocation
        .followups
        .exile_on_departure
        .then(|| effect_ids.next().ok_or(EngineFault::EffectIdentity))
        .transpose()?;
    let haste_effect = relocation
        .followups
        .unearth
        .map(|_| effect_ids.next().ok_or(EngineFault::EffectIdentity))
        .transpose()?;
    let schedule_effect = relocation
        .followups
        .unearth
        .map(|_| effect_ids.next().ok_or(EngineFault::EffectIdentity))
        .transpose()?;
    let mut then: Vec<_> = (granted_ability.is_some()
        || relocation.followups.exile_on_departure
        || relocation.followups.unearth.is_some()
        || relocation.followups.suspect)
        .then(|| ConditionalZoneMoveFollowup::ApplyMovedObjectEffects {
            continuous_effect,
            replacement_effect,
            ability: granted_ability,
            source: relocation.source.clone(),
            controller: relocation.controller,
            program: relocation.program,
            counter_change: None,
            unearth: relocation.followups.unearth,
            keyword_until_next_turn: None,
            suspect: relocation.followups.suspect,
            haste_effect,
            schedule_effect,
        })
        .into_iter()
        .collect();
    // A player who is no defending player leaves the creature out of combat
    // (rule 508.4a).
    if let Some(entry) = &relocation.followups.attacking
        && engine.active_player() == Some(entry.controller)
        && engine
            .legal_defenders(entry.controller)
            .contains(&entry.defending_player)
    {
        then.push(ConditionalZoneMoveFollowup::EnterAttacking(entry.clone()));
    }
    if relocation.followups.chooses_attacked
        && let Some(entry) = first_attack(engine, relocation.controller)
    {
        then.push(ConditionalZoneMoveFollowup::EnterAttackingChosen(entry));
    }
    Ok(Some(ConditionalZoneMovePlan::Single { request, then }))
}

/// The replacement that exiles `target` instead of any other departure from
/// the battlefield.
fn departure_exile_event(
    query: RulesQuery<'_>,
    effect: EffectId,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    program: vizier_content_magic::ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect,
        game: query.address().game,
        flow: Some(query.address().flow),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: query.next_timestamp(),
        duration: Duration::Permanent,
        program,
        kind: EffectKind::Replacement(crate::state::ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::ZoneMove,
            predicate: Some(crate::state::LEAVES_BATTLEFIELD_EXILE_PREDICATE),
            priority: crate::state::LEAVES_BATTLEFIELD_EXILE_CLASS,
            remaining: None,
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    }))
}

/// One departure replacement for each of `objects` that is still a permanent.
/// An object that left the battlefield is a new object (rule 400.7), so it
/// gets none.
pub(super) fn departure_exile_events(
    query: RulesQuery<'_>,
    effect_ids: &mut impl Iterator<Item = EffectId>,
    source: &ObjectReference,
    controller: vizier_core::PlayerId,
    program: vizier_content_magic::ProgramId,
    objects: &[ObjectReference],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut mutations = Vec::new();
    for object in objects {
        let ObjectReference::Live(target) = object else {
            continue;
        };
        if !matches!(
            query.object(*target).map(|object| &object.role),
            Some(ObjectRole::Permanent(_))
        ) {
            continue;
        }
        let effect = effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        mutations.push(departure_exile_event(
            query, effect, source, controller, program, *target,
        ));
    }
    Ok(mutations)
}

/// The entry of a creature that `controller` puts onto the battlefield
/// attacking, before the choice of what it attacks. A creature of another
/// player than the attacking one enters and does not attack (rule 508.4).
/// The work is linear in the permanents.
fn first_attack(
    engine: &MagicEngine,
    controller: PlayerId,
) -> Option<crate::game::ninjutsu::AttackingEntry> {
    if engine.active_player() != Some(controller) || engine.active_flow().combat.is_none() {
        return None;
    }
    // The first of the choices, which holds when it is the only one.
    let defending_player = *engine.legal_defenders(controller).first()?;
    Some(crate::game::ninjutsu::AttackingEntry {
        controller,
        defender: TargetRef::Player(defending_player),
        defending_player,
    })
}

pub(super) fn add_entry_counters(
    request: &mut crate::state::ZoneChangeRequest,
    counter: i64,
    amount: i64,
) -> Result<(), EngineFault> {
    let kind = super::source_counter::kind_id_from_runtime_tag(counter)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let crate::state::ZoneDestination::Move { counters, .. } = &mut request.destination else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let before = counters
        .get(&kind)
        .copied()
        .unwrap_or(crate::state::GameInt::ZERO);
    if let Some((_, after)) =
        vizier_engine::counter::plan_change_after(before, amount.into(), std::iter::empty())
            .map_err(|_| EngineFault::ProgramEvaluation)?
    {
        counters.insert(kind, after);
    }
    Ok(())
}

pub(super) fn stage_effects(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    context: &MovedObjectEffectContext,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !matches!(
        state
            .objects()
            .get(context.target)
            .map(|object| &object.role),
        Some(ObjectRole::Permanent(_))
    ) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let query = queries.query(state);
    let mut mutations = Vec::new();
    let effect_source = if context.unearth.is_some() {
        ObjectReference::Live(context.target)
    } else {
        context.source.clone()
    };
    if let Some((effect, ability)) = context.continuous_effect.zip(context.ability) {
        let Some(MagicEventKind::EffectCreated(mut grant)) = query.grant_ability_effect(
            effect,
            super::effect_creation::ContinuousEffectContext {
                color_words: None,
                source_object: &context.source,
                duration_source: &context.source,
                controller: context.controller,
                provenance_program: context.program,
            },
            context.target,
            ability,
            false,
            false,
        )?
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        grant.duration = Duration::Permanent;
        mutations.push(MagicEventKind::EffectCreated(grant));
    }
    if let Some(effect) = context.replacement_effect {
        mutations.push(departure_exile_event(
            query,
            effect,
            &effect_source,
            context.controller,
            context.program,
            context.target,
        ));
    }
    if let Some((haste_effect, schedule_effect, ability)) = context
        .haste_effect
        .zip(context.schedule_effect)
        .zip(context.unearth)
        .map(|((haste, schedule), ability)| (haste, schedule, ability))
    {
        let haste = queries
            .pack
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .ok_or(EngineFault::Characteristics)?;
        let MagicEventKind::EffectCreated(mut grant) = query.keyword_effect(
            haste_effect,
            &effect_source,
            context.controller,
            context.program,
            context.target,
            haste,
        ) else {
            unreachable!("keyword grant creates an effect");
        };
        grant.duration = Duration::WhileSource(ObjectReference::Live(context.target));
        mutations.push(MagicEventKind::EffectCreated(grant));
        mutations.push(super::schedule::program_event(
            query,
            schedule_effect,
            super::schedule::ScheduledProgramContext {
                source: ObjectReference::Live(context.target),
                controller: context.controller,
                provenance_program: context.program,
            },
            ability,
            vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            &[],
        )?);
        // The move can retire a grant locked to the graveyard card. Its
        // freed slot precedes the IDs predicted before the move. Allocate
        // the whole unearth sequence in creation order on the staged state.
        if state.effects().len() < state.effects().slot_count() {
            let ids = query.next_effect_ids(mutations.len())?;
            for (mutation, id) in mutations.iter_mut().zip(ids) {
                let MagicEventKind::EffectCreated(effect) = mutation else {
                    return Err(EngineFault::InvalidResolutionEffect);
                };
                effect.id = id;
            }
        }
    }
    if let Some((effect, keyword)) = context.keyword_until_next_turn {
        let MagicEventKind::EffectCreated(mut grant) = query.keyword_effect(
            effect,
            &context.source,
            context.controller,
            context.program,
            context.target,
            keyword,
        ) else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        grant.duration = Duration::UntilNextTurn {
            game: state.active_game_id(),
            flow: state.active_flow_address().flow,
            player: context.controller,
            created_during: query.active_flow().turn.turn,
        };
        mutations.push(MagicEventKind::EffectCreated(grant));
    }
    if let Some((counter_kind, amount)) = context.counter_change {
        super::source_counter::change(
            query,
            &ObjectReference::Live(context.target),
            counter_kind,
            amount,
            &mut mutations,
        )?;
    }
    if context.suspect {
        super::suspect::plan(query, &TargetRef::Object(context.target), &mut mutations)?;
    }
    Ok(mutations)
}

pub(super) struct MovedObjectEffectContext {
    pub target: ObjectId,
    pub continuous_effect: Option<EffectId>,
    pub replacement_effect: Option<EffectId>,
    pub ability: Option<vizier_content_magic::AbilityDefId>,
    pub source: ObjectReference,
    pub controller: vizier_core::PlayerId,
    pub program: vizier_content_magic::ProgramId,
    pub counter_change: Option<(i64, i64)>,
    pub unearth: Option<vizier_content_magic::AbilityDefId>,
    pub suspect: bool,
    pub haste_effect: Option<EffectId>,
    pub schedule_effect: Option<EffectId>,
    pub keyword_until_next_turn: Option<(EffectId, vizier_content_magic::KeywordAbilityId)>,
}
