//! A linked exile group and its one-shot end-step return use independent effects.
use super::{
    Duration, EffectId, EffectKind, EffectKindId, EngineFault, MagicEngine, MagicEventKind,
    ObjectReference, RuleTag, RulesSource, StackAbilityState, TargetRef, TypedValue, begin_group,
};

pub(in crate::game) const RULE: RuleTag = RuleTag(702_031);
pub(in crate::game) const OPERATION: EffectKindId = EffectKindId(11);

pub(in crate::game) fn begin(
    engine: &MagicEngine,
    ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut events = begin_group(engine, ids, ability, target, true, (RULE, OPERATION, false))?;
    let Some(MagicEventKind::ZoneChanged(batch)) = events.first() else {
        return Ok(events);
    };
    let source = match &ability.source {
        ObjectReference::Live(object) => batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == *object)
            .map_or_else(
                || ability.source.clone(),
                |transition| ObjectReference::LastKnown(transition.last_known.id),
            ),
        ObjectReference::LastKnown(_) => ability.source.clone(),
    };
    let Some(MagicEventKind::EffectCreated(marker)) = events.last_mut() else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    marker.source = RulesSource::Object(source.clone());
    let EffectKind::Scheduled(scheduled) = &marker.kind else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let primary = scheduled
        .tracked
        .first()
        .ok_or(EngineFault::ZoneChange)?
        .clone();
    let linked = engine
        .pack
        .catalog()
        .linked_ability_pair(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    events.push(super::super::schedule::effect_event(
        engine,
        ids.next().ok_or(EngineFault::EffectIdentity)?,
        super::super::schedule::DelayedTriggerSpec {
            source,
            controller: ability.controller,
            program: ability.program,
            ability: linked,
            event_kind: super::super::schedule::NEXT_END_STEP_SCHEDULE,
            captured: vec![TypedValue::Object(primary)],
            cancellation_cost: None,
            duration: Duration::Permanent,
        },
    ));
    Ok(events)
}

pub(in crate::game) fn release(
    engine: &MagicEngine,
    target: &TargetRef,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let TargetRef::Object(primary) = target else {
        return Ok(Vec::new());
    };
    let Some((id, effect, scheduled, lki)) =
        engine.state.active_effects().find_map(|(id, effect)| {
            let EffectKind::Scheduled(scheduled) = &effect.kind else {
                return None;
            };
            let [TypedValue::Object(ObjectReference::LastKnown(lki))] = effect.captured.as_slice()
            else {
                return None;
            };
            (scheduled.event_kind == RULE
                && scheduled.operation == OPERATION
                && scheduled.tracked.first().is_some_and(|reference| {
                    engine
                        .rules_query()
                        .reference_object(reference)
                        .is_some_and(|object| object.id == *primary)
                }))
            .then_some((id, effect, scheduled, *lki))
        })
    else {
        return Ok(Vec::new());
    };
    let release = super::Release {
        effect_id: id,
        effect,
        scheduled,
        primary_lki: lki,
    };
    let mut requests = super::returning(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &release,
    )?;
    // This release is a step of a resolution and has no question of its own:
    // a card that would ask stays in exile.
    if super::entry::may_ask(&engine.state, engine.query_environment(), &requests)? {
        requests.clear();
    }
    super::release_group(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        &release,
        requests.into_iter().next(),
    )
}
