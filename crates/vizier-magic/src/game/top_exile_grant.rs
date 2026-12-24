//! Replace a public exile grant only after the next successful linked move.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::{ObjectId, PlayerId};

use super::command::{conditional_zone_move_successor, faulted};
use super::query::RulesQuery;
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CommittedEvent, Duration, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    REPLACEABLE_TOP_EXILE_GRANT, RuleQueryEffect, RuleQueryKind, RulesSource, StackAbilityState,
    TypedValue, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    player: PlayerId,
) -> MagicOutcome {
    if player != ability.controller || !is_producer(engine.rules_query(), ability.program) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let moves = match super::library_top_exile::top_exile_moves(engine, player, 1) {
        Ok(moves) => moves,
        Err(error) => return faulted(error),
    };
    super::library_top_exile::finish_resolution_instant(
        meta,
        object,
        engine,
        InstantResolutionEffects {
            mutations: vec![start_resolving(engine, object)],
            before_zone_change_batches: vec![moves],
            ..InstantResolutionEffects::default()
        },
    )
}

pub(super) struct ExileAttempt {
    request: ZoneChangeRequest,
    source: ObjectReference,
    player: PlayerId,
    program: vizier_content_magic::ProgramId,
}

pub(super) fn observe_attempt(
    query: RulesQuery<'_>,
    source: &RulesSource,
    requests: &[ZoneChangeRequest],
) -> Option<ExileAttempt> {
    let [request] = requests else {
        return None;
    };
    if !matches!(&request.destination, ZoneDestination::Move { location, .. }
        if *location == query.location(ZoneKind::Exile, None))
    {
        return None;
    }
    let RulesSource::Object(ObjectReference::Live(stack_object)) = source else {
        return None;
    };
    let card = query.object(request.object)?;
    let player = query.owner(card.id)?;
    let library = query.location(ZoneKind::Library, Some(player));
    if card.location != library
        || query.objects_in(library).last() != Some(&card.id)
        || !query.is_resolving_object(*stack_object)
    {
        return None;
    }
    let ObjectRole::StackAbility(ability) = &query.resolution_object(*stack_object)?.role else {
        return None;
    };
    (ability.controller == player && is_producer(query, ability.program)).then(|| ExileAttempt {
        request: request.clone(),
        source: ability.source.clone(),
        player,
        program: ability.program,
    })
}

impl ExileAttempt {
    pub(super) fn after_arrival(
        self,
        query: RulesQuery<'_>,
        events: &[CommittedEvent],
    ) -> Result<Option<MagicEventKind>, EngineFault> {
        let Some(card) = conditional_zone_move_successor(events, &self.request, false)
            .filter(|card| public_exile_card(query, *card, self.player))
        else {
            return Ok(None);
        };
        let source = RulesSource::Object(self.source);
        let mut previous = query.effects().filter(|(_, effect)| {
            effect.source == source
                && effect.controller == Some(self.player)
                && matches!(&effect.kind, EffectKind::Query(rule)
                    if rule.query == REPLACEABLE_TOP_EXILE_GRANT)
        });
        let prior = previous.next().map(|(_, effect)| effect);
        if previous.next().is_some() {
            return Err(EngineFault::EffectIdentity);
        }
        let id = match prior {
            Some(effect) => effect.id,
            None => query
                .next_effect_ids(1)?
                .pop()
                .ok_or(EngineFault::EffectIdentity)?,
        };
        let effect = EffectState {
            id,
            game: query.address().game,
            flow: Some(query.active_flow_id()),
            source,
            controller: Some(self.player),
            created_at: query.next_timestamp(),
            duration: Duration::Permanent,
            program: self.program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind: RuleQueryKind::Permission,
                query: REPLACEABLE_TOP_EXILE_GRANT,
                predicate: None,
                priority: 0,
            }),
            captured: vec![TypedValue::Object(ObjectReference::Live(card))],
        };
        Ok(Some(if let Some(before) = prior {
            MagicEventKind::EffectChanged {
                effect: id,
                before: Box::new(before.clone()),
                after: Box::new(effect),
            }
        } else {
            MagicEventKind::EffectCreated(Box::new(effect))
        }))
    }
}

pub(super) fn validate(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    let (
        RulesSource::Object(source),
        Some(player),
        Duration::Permanent,
        EffectKind::Query(rule),
        [TypedValue::Object(ObjectReference::Live(card))],
    ) = (
        &effect.source,
        effect.controller,
        &effect.duration,
        &effect.kind,
        effect.captured.as_slice(),
    )
    else {
        return false;
    };
    rule.kind == RuleQueryKind::Permission
        && rule.query == REPLACEABLE_TOP_EXILE_GRANT
        && rule.predicate.is_none()
        && rule.priority == 0
        && is_producer(query, effect.program)
        && query
            .reference_object(source)
            .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_)))
        && public_exile_card(query, *card, player)
}

fn is_producer(query: RulesQuery<'_>, program: vizier_content_magic::ProgramId) -> bool {
    query
        .pack
        .verified_program(program)
        .is_some_and(|(program, _)| vizier_rules::is_top_exile_grant(program))
}

fn public_exile_card(query: RulesQuery<'_>, card: ObjectId, player: PlayerId) -> bool {
    query.owner(card) == Some(player)
        && query.object(card).is_some_and(|object| {
            object.location == query.location(ZoneKind::Exile, None)
                && matches!(object.role, ObjectRole::ZoneCard)
                && object
                    .representation
                    .card_like()
                    .is_some_and(|card| card.face.face_down.is_none())
        })
}

#[cfg(test)]
#[path = "top_exile_grant_tests.rs"]
mod tests;
