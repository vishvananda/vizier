//! Licid's one continuous effect owns its type change and lost activation.
use super::command::{BoundaryPlan, faulted};
use super::query::RulesQuery;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    AffectedSetPolicy, CharacteristicEffectOperation, CharacteristicRules, Color, ContinuousEffect,
    ContinuousLayer, Duration, EffectKind, EffectKindId, EffectState, LayerPart, MagicEventKind,
    MagicState, ManaKind, ManaRequirement, ObjectReference, ObjectRole, RulesSource,
    StackAbilityState, TargetRef, TypedValue, ZoneChangeRequest,
};
use vizier_core::ObjectId;

pub(super) const AURA_FORM_TYPE: EffectKindId = EffectKindId(31);
pub(super) const REMOVE_ABILITY: EffectKindId = EffectKindId(32);

pub(super) fn register(rules: &mut CharacteristicRules) {
    rules
        .register_effect_operation(AURA_FORM_TYPE, CharacteristicEffectOperation::BecomeAura)
        .expect("unique Aura form operation");
    rules
        .register_effect_operation(
            REMOVE_ABILITY,
            CharacteristicEffectOperation::RemoveAbility { ability_capture: 0 },
        )
        .expect("unique ability removal operation");
}

pub(super) fn active(state: &MagicState, source: ObjectId) -> bool {
    state.effects().iter().any(|(_, value)| {
        value.source == RulesSource::Object(ObjectReference::Live(source))
            && crate::state::duration_active(state, &value.duration)
            && matches!(&value.kind, EffectKind::Continuous(effect)
                if effect.parts.iter().any(|part| part.operation == AURA_FORM_TYPE))
    })
}

pub(super) fn payment(
    query: RulesQuery<'_>,
    effect: crate::state::EffectId,
) -> Option<(EffectState, Vec<crate::state::ManaRequirement>)> {
    let before = query.effect(effect)?;
    let EffectKind::Continuous(continuous) = &before.kind else {
        return None;
    };
    if !query.duration_active(&before.duration)
        || !continuous
            .parts
            .iter()
            .any(|part| part.operation == AURA_FORM_TYPE)
    {
        return None;
    }
    let (kind, _) = vizier_content_magic::licid::decode_resolution(
        query.pack.catalog().program(before.program)?,
    )?;
    let kind = super::mana_permission::mana_kind(kind);
    let requirement = match kind {
        ManaKind::White => ManaRequirement::Colored(Color::White, 1_i64.into()),
        ManaKind::Blue => ManaRequirement::Colored(Color::Blue, 1_i64.into()),
        ManaKind::Black => ManaRequirement::Colored(Color::Black, 1_i64.into()),
        ManaKind::Red => ManaRequirement::Colored(Color::Red, 1_i64.into()),
        ManaKind::Green => ManaRequirement::Colored(Color::Green, 1_i64.into()),
        ManaKind::Colorless => ManaRequirement::Colorless(1_i64.into()),
    };
    Some((before.clone(), vec![requirement]))
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    target: &TargetRef,
) -> MagicOutcome {
    let mut after = Vec::new();
    if let (ObjectReference::Live(source), TargetRef::Object(target)) = (&ability.source, target)
        && engine
            .state
            .objects()
            .get(*source)
            .is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_)))
    {
        let events = form_events(engine, ability, *source, *target);
        match events {
            Ok(events) => after = events,
            Err(error) => return faulted(error),
        }
    }
    after.push(super::resolve::stop_resolving(engine, object));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ability.source.clone()),
        BoundaryPlan {
            before: vec![super::resolve::start_resolving(engine, object)],
            zone_change_batches: vec![vec![ZoneChangeRequest::retire(object)]],
            after,
            ..BoundaryPlan::default()
        },
        engine.priority_starter(),
    )
}

fn form_events(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    source: ObjectId,
    target: ObjectId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let id = engine
        .state
        .effects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::EffectIdentity)?[0];
    let catalog = engine.pack.catalog();
    let parent = catalog
        .ability(ability.definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    let enchant = vizier_content_magic::licid::enchant_ability(catalog, parent)
        .ok_or(EngineFault::AbilityDefinition)?
        .id;
    let timestamp = engine.state.next_timestamp;
    let parts = [
        (ContinuousLayer::Type, AURA_FORM_TYPE, 0..0),
        (ContinuousLayer::Ability, REMOVE_ABILITY, 0..1),
        (
            ContinuousLayer::Ability,
            super::command::GRANTED_ABILITY_EFFECT,
            1..3,
        ),
    ]
    .into_iter()
    .map(|(layer, operation, capture_range)| LayerPart {
        layer,
        operation,
        capture_range,
        timestamp,
        depends_on: Vec::new(),
        reads: Vec::new(),
        writes: Vec::new(),
    })
    .collect();
    let effect = EffectState {
        id,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(ability.source.clone()),
        controller: Some(ability.controller),
        created_at: timestamp,
        duration: Duration::WhileSource(ability.source.clone()),
        program: ability.program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ability.source.clone()]),
            duration_conditions: Vec::new(),
            parts,
        }),
        captured: vec![
            TypedValue::AbilityDefinition(ability.definition),
            TypedValue::Object(ability.source.clone()),
            TypedValue::AbilityDefinition(enchant),
        ],
    };
    let mut events = vec![MagicEventKind::EffectCreated(Box::new(effect))];
    // Attachment can fail (self, protection); the type change still happened,
    // and the unattached Aura then goes to its owner's graveyard as an SBA.
    let (view, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(ability.source.clone()),
        crate::state::CauseRef::Command(vizier_core::ClientCommandId(0)),
        vec![super::command::InitialMutation::Events(events.clone())],
    )?;
    let creature = engine
        .pack
        .creature_type()
        .ok_or(EngineFault::Characteristics)?;
    if super::state_based::valid_aura_target(
        &view,
        engine.query_environment(),
        source,
        &vizier_content_magic::TargetPredicate::PermanentTypes(vec![creature]),
        crate::state::RelationEndpoint::Object(target),
    )? {
        events.extend(super::reconfigure::detach_events(engine, &ability.source));
        events.push(super::aura_resolution::attachment_event(
            engine, source, target,
        )?);
    }
    Ok(events)
}

#[cfg(test)]
#[path = "licid_tests.rs"]
pub(crate) mod tests;
