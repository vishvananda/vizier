#[path = "combat_role_capture.rs"]
pub(super) mod combat_role_capture;

use super::combat_pair_triggers::{CombatPairObservation, observe_pair};
use vizier_content_magic::TriggerSubject;

use crate::state::RulesSource;
use vizier_core::{EventSeq, ObjectId};

use super::{EngineFault, MagicEngine};
use crate::state::{CombatState, EffectKind, ObjectReference, TypedValue};

pub(super) fn combat_block_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut observed = Vec::new();
    for blocker in &combat.blockers {
        if blocker.origin != crate::state::BlockOrigin::PutBlocking {
            observed.extend(becomes_blocking_triggers(
                engine,
                combat,
                blocker.blocker,
                caused_by,
            )?);
        }
        for attacker in &blocker.attackers {
            observe_pair(
                engine,
                *attacker,
                blocker.blocker,
                CombatPairObservation {
                    role: TriggerSubject::CombatAttacker,
                    origin: blocker.origin,
                },
                caused_by,
                &mut observed,
            )?;
            observe_pair(
                engine,
                blocker.blocker,
                *attacker,
                CombatPairObservation {
                    role: TriggerSubject::CombatBlocker,
                    origin: blocker.origin,
                },
                caused_by,
                &mut observed,
            )?;
        }
    }
    for attacker in &combat.attackers {
        if attacker.block_status == (crate::state::BlockStatus::BecameBlocked { event: caused_by })
            || combat
                .blockers
                .iter()
                .any(|blocker| blocker.attackers.contains(&attacker.attacker))
        {
            observed.extend(becomes_blocked_triggers(
                engine,
                combat,
                attacker.attacker,
                caused_by,
            )?);
        }
    }
    observed.extend(delayed_combat_block_triggers(engine, combat, caused_by)?);
    Ok(observed)
}

fn delayed_combat_block_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let query = engine.rules_query();
    let mut observed = Vec::new();
    for (_, effect) in query.effects() {
        let EffectKind::DelayedTrigger(delayed) = &effect.kind else {
            continue;
        };
        if delayed.event_kind != super::schedule::CATALOG_COMBAT_BLOCK_SCHEDULE
            || effect.flow.is_some_and(|flow| flow != query.address().flow)
            || !query.duration_active(&effect.duration)
        {
            continue;
        }
        let ability = query
            .pack
            .catalog()
            .ability(delayed.ability)
            .ok_or(EngineFault::AbilityDefinition)?;
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if trigger.event != vizier_content_magic::TriggerEventKind::BecomesBlocking {
            continue;
        }
        if ability.kind != vizier_content_magic::AbilityKind::Triggered
            || ability.programs.resolution.is_none()
            || !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            || effect.captured.len() != 1
            || !matches!(effect.captured.last(), Some(TypedValue::Object(_)))
        {
            return Err(EngineFault::UnsupportedTriggerEffect);
        }
        let RulesSource::Object(effect_source) = &effect.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let controller = effect
            .controller
            .ok_or(EngineFault::UnsupportedTriggerEffect)?;
        if delayed_source_applies_to_each_blocker(query.pack.catalog(), ability) {
            observed.extend(
                combat
                    .blockers
                    .iter()
                    .filter(|declaration| {
                        declaration.origin != crate::state::BlockOrigin::PutBlocking
                    })
                    .map(|declaration| super::triggers::ObservedTrigger {
                        address: query.address(),
                        ability: ability.clone(),
                        source: ObjectReference::Live(declaration.blocker),
                        controller,
                        caused_by,
                        captured: Vec::new(),
                    }),
            );
            continue;
        }
        let ObjectReference::Live(source) = effect_source else {
            continue;
        };
        let became_blocking = combat.blockers.iter().any(|declaration| {
            declaration.origin != crate::state::BlockOrigin::PutBlocking
                && declaration.blocker == *source
                && trigger.observes(vizier_content_magic::TriggerEventKind::BecomesBlocking)
        });
        let became_blocked = combat.blockers.iter().any(|declaration| {
            declaration.origin != crate::state::BlockOrigin::PutBlocking
                && declaration.attackers.contains(source)
                && trigger.observes(vizier_content_magic::TriggerEventKind::BecomesBlocked)
        });
        if !became_blocking && !became_blocked {
            continue;
        }
        if trigger.subject != vizier_content_magic::TriggerSubject::Source {
            return Err(EngineFault::UnsupportedTriggerEffect);
        }
        observed.push(super::triggers::ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: effect_source.clone(),
            controller,
            caused_by,
            captured: Vec::new(),
        });
    }
    Ok(observed)
}

pub(in crate::game) fn delayed_source_applies_to_each_blocker(
    catalog: &vizier_content_magic::DefinitionCatalog,
    delayed: &vizier_content_magic::AbilityDefinition,
) -> bool {
    catalog
        .continuous_program_owner(delayed.id)
        .is_some_and(|primary| primary.kind == vizier_content_magic::AbilityKind::Spell)
}

pub(super) fn becomes_blocking_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    source: ObjectId,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut observed = source_combat_event_triggers(
        engine,
        combat,
        source,
        vizier_content_magic::TriggerEventKind::BecomesBlocking,
        caused_by,
    )?;
    super::combat_attached_triggers::observe_declaration(
        engine,
        source,
        vizier_content_magic::TriggerEventKind::BecomesBlocking,
        caused_by,
        &mut observed,
    )?;
    Ok(observed)
}

fn source_combat_event_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    source: ObjectId,
    event: vizier_content_magic::TriggerEventKind,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let characteristics = engine
        .current_characteristics(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let controller = characteristics
        .controller
        .ok_or(EngineFault::TriggerPlayer)?;
    let opponents = match event {
        vizier_content_magic::TriggerEventKind::BecomesBlocking => combat
            .blockers
            .iter()
            .filter(|declaration| declaration.blocker == source)
            .flat_map(|declaration| declaration.attackers.iter().copied())
            .collect::<Vec<_>>(),
        vizier_content_magic::TriggerEventKind::BecomesBlocked => combat
            .blockers
            .iter()
            .filter(|declaration| declaration.attackers.contains(&source))
            .map(|declaration| declaration.blocker)
            .collect::<Vec<_>>(),
        _ => return Err(EngineFault::UnsupportedTriggerEffect),
    };
    let mut observed = Vec::new();
    for ability in characteristics
        .abilities
        .iter()
        .filter_map(|ability| engine.pack.catalog().ability(*ability))
    {
        let Some(trigger) = ability.trigger.as_ref() else {
            continue;
        };
        if ability.kind != vizier_content_magic::AbilityKind::Triggered
            || ability.programs.resolution.is_none()
            || !ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
            || !trigger.observes(event)
            || !trigger.object_filter.as_ref().is_none_or(|predicate| {
                opponents.iter().any(|opponent| {
                    super::query::predicate_matches(
                        engine,
                        predicate,
                        controller,
                        None,
                        &crate::state::TargetRef::Object(*opponent),
                    )
                })
            })
        {
            continue;
        }
        observed.push(super::triggers::ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller,
            caused_by,
            captured: combat_role_capture::capture(combat, source, &trigger.captures)?,
        });
    }
    Ok(observed)
}

/// Collects the source's own becomes-blocked triggers (CR 509.1h), including
/// abilities a resolved effect granted it for the turn.
pub(super) fn becomes_blocked_triggers(
    engine: &MagicEngine,
    combat: &CombatState,
    source: ObjectId,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut observed = source_combat_event_triggers(
        engine,
        combat,
        source,
        vizier_content_magic::TriggerEventKind::BecomesBlocked,
        caused_by,
    )?;
    super::combat_attached_triggers::observe_declaration(
        engine,
        source,
        vizier_content_magic::TriggerEventKind::BecomesBlocked,
        caused_by,
        &mut observed,
    )?;
    Ok(observed)
}

pub(super) fn combat_block_pair_triggers(
    engine: &MagicEngine,
    blocker: ObjectId,
    attacker: ObjectId,
    caused_by: EventSeq,
) -> Result<Vec<super::triggers::ObservedTrigger>, EngineFault> {
    let mut observed = Vec::new();
    observe_pair(
        engine,
        attacker,
        blocker,
        CombatPairObservation {
            role: TriggerSubject::CombatAttacker,
            origin: crate::state::BlockOrigin::EffectMadeBlocking,
        },
        caused_by,
        &mut observed,
    )?;
    observe_pair(
        engine,
        blocker,
        attacker,
        CombatPairObservation {
            role: TriggerSubject::CombatBlocker,
            origin: crate::state::BlockOrigin::EffectMadeBlocking,
        },
        caused_by,
        &mut observed,
    )?;
    Ok(observed)
}
