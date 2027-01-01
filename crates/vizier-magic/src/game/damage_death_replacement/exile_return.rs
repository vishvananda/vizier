//! The return belongs to the replacement the player actually applied.
//! Its one-shot trigger outlives the rule that created it (603.7, 614.6).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::{EngineFault, query::RulesQuery, rule_query_effect, schedule};
use crate::state::{
    Duration, EffectKind, EffectState, ExileBody, MagicEventKind, ObjectReference, ObjectRole,
    RuleQueryKind, RulesSource, TypedValue, ZoneChangeBatch, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityDefId, delayed_arrivals};

pub(super) fn is_rule(effect: &EffectState) -> bool {
    matches!(&effect.kind, EffectKind::Query(rule)
        if rule.kind == RuleQueryKind::Restriction
            && rule.query == rule_query_effect::EXILE_CONTROLLED_UNTIL_END_STEP)
}

/// The original spell remains the source even though it normally left
/// the stack. Resolve the linked payload from its face, never from a
/// successor of that spell.
fn payload(query: RulesQuery<'_>, effect: &EffectState) -> Option<AbilityDefId> {
    let RulesSource::Object(source) = &effect.source else {
        return None;
    };
    let row = query.reference_object(source)?;
    let ObjectRole::Spell(spell) = &row.role else {
        return None;
    };
    if spell.program != effect.program || effect.controller != Some(spell.controller) {
        return None;
    }
    let face = row.representation.card_like()?.face.face;
    let creator = query.pack.spell_ability_definition_for_face(face)?;
    let catalog = query.pack.catalog();
    let child = catalog.ability(catalog.linked_ability_pair(creator.id)?)?;
    (delayed_arrivals::producer(catalog, child) == Some(effect.program)).then_some(child.id)
}

/// Validate both the turn rule and the independent end-step registrations
/// after graph handles have been bound. An exiled token contributes an empty
/// set. A later departure retains the exile occurrence in last known information.
pub(in crate::game) fn valid(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    let is_producer = || {
        query
            .pack
            .catalog()
            .program(effect.program)
            .is_some_and(delayed_arrivals::schedules_exile_return)
    };
    match &effect.kind {
        EffectKind::Query(_) if is_rule(effect) => {
            is_producer()
                && matches!(effect.duration, Duration::UntilEndOfTurn(_))
                && matches!(effect.captured.as_slice(), [TypedValue::Player(player)]
                    if Some(*player) == effect.controller)
                && payload(query, effect).is_some()
        }
        EffectKind::DelayedTrigger(trigger) if is_producer() => {
            trigger.event_kind == schedule::NEXT_END_STEP_SCHEDULE
                && effect.duration == Duration::Permanent
                && payload(query, effect) == Some(trigger.ability)
                && effect.captured.iter().all(|value| {
                    let TypedValue::Object(reference) = value else {
                        return false;
                    };
                    query.reference_object(reference).is_some_and(|row| {
                        row.location == query.location(ZoneKind::Exile, None) && !row.is_token()
                    })
                })
        }
        EffectKind::Continuous(_)
        | EffectKind::Prevention(_)
        | EffectKind::Query(_)
        | EffectKind::Replacement(_)
        | EffectKind::Scheduled(_)
        | EffectKind::DelayedTrigger(_) => true,
    }
}

/// Join only winning replacements to their own transitions, including
/// all components of a merged permanent. Allocate no index on ordinary moves.
pub(in crate::game) fn registrations(
    query: RulesQuery<'_>,
    requests: &[ZoneChangeRequest],
    batch: &ZoneChangeBatch,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut replacements = requests
        .iter()
        .filter_map(|request| match request.exile_body {
            Some(ExileBody::DelayedReturn(id)) => Some((request.object, id)),
            Some(ExileBody::Static(..)) | None => None,
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    if replacements.is_empty() {
        return Ok(Vec::new());
    }
    let exile = query.location(ZoneKind::Exile, None);
    let mut ids = query.next_effect_ids(replacements.len())?.into_iter();
    let mut events = Vec::with_capacity(replacements.len());
    for transition in &batch.transitions {
        let Some(id) = replacements.remove(&transition.old_object) else {
            continue;
        };
        let rule = query
            .effect(id)
            .filter(|effect| is_rule(effect))
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let RulesSource::Object(source) = &rule.source else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let arrivals = transition
            .successors
            .iter()
            .filter(|arrival| arrival.to.location == exile);
        let mut captured = Vec::new();
        let mut arrived = false;
        for arrival in arrivals {
            arrived = true;
            if !arrival.object.is_token() {
                captured.push(TypedValue::Object(ObjectReference::Live(arrival.object.id)));
            }
        }
        if !arrived {
            continue;
        }
        if !schedule::arrivals::valid(&captured) {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        events.push(schedule::effect_event(
            query,
            ids.next().ok_or(EngineFault::EffectIdentity)?,
            schedule::DelayedTriggerSpec {
                source: source.clone(),
                controller: rule
                    .controller
                    .ok_or(EngineFault::InvalidResolutionEffect)?,
                program: rule.program,
                ability: payload(query, rule).ok_or(EngineFault::AbilityDefinition)?,
                event_kind: schedule::NEXT_END_STEP_SCHEDULE,
                captured,
                cancellation_cost: None,
                duration: Duration::Permanent,
            },
        ));
    }
    Ok(events)
}
