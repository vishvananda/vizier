use vizier_core::ObjectId;

use super::command::{ConditionalZoneMoveFollowup, ConditionalZoneMovePlan};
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
        if engine.state.objects().get(*source).is_none_or(|object| {
            object.location != engine.location(ZoneKind::Hand, Some(relocation.controller))
        }) {
            return Ok(None);
        }
    }
    let request = if relocation.followups.attacking.is_some() {
        super::zone_move::plan_with_tapped(
            engine,
            relocation.target,
            relocation.destination,
            relocation.controller,
            true,
        )?
    } else {
        super::zone_move::plan(
            engine,
            relocation.target,
            relocation.destination,
            relocation.controller,
        )?
    };
    let Some(mut request) = request else {
        return Ok(None);
    };
    // "With counters" is part of entry, so ETB observations and entry
    // replacements see the complete successor. Keep the shared counter math.
    if let Some((counter, amount)) = relocation.followups.counter_change {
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
    if let Some(entry) = &relocation.followups.attacking {
        then.push(ConditionalZoneMoveFollowup::EnterAttacking(entry.clone()));
    }
    Ok(Some(ConditionalZoneMovePlan::Single { request, then }))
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
        mutations.push(MagicEventKind::EffectCreated(EffectState {
            id: effect,
            game: state.active_game_id(),
            flow: Some(state.active_flow_address().flow),
            source: RulesSource::Object(effect_source.clone()),
            controller: Some(context.controller),
            created_at: state.next_timestamp,
            duration: Duration::Permanent,
            program: context.program,
            kind: EffectKind::Replacement(crate::state::ReplacementEffect {
                proposal_kind: vizier_rules::ProposalKind::ZoneMove,
                predicate: Some(crate::state::LEAVES_BATTLEFIELD_EXILE_PREDICATE),
                priority: crate::state::LEAVES_BATTLEFIELD_EXILE_CLASS,
                remaining: None,
            }),
            captured: vec![TypedValue::Object(ObjectReference::Live(context.target))],
        }));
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
