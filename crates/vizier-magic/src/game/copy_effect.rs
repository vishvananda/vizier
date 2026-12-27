//! A copy effect on permanents (CR 611.2c, 613.2a, 707.2).
//!
//! The copied values are read once, as the effect starts, and stored as the
//! newest copy layer of each affected permanent, so every reader of copiable
//! values sees them. An effect that can end keeps the older layers beneath its
//! own and owns one continuous effect for each permanent. The removal of that
//! effect removes the layer.

use std::collections::BTreeMap;

use vizier_content_magic::{AbilityDefId, DefinitionCatalog, ProgramId, REFLEXIVE_LINK_ROLE};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::DurationKind;

use super::command::BECOME_COPY_EFFECT;
use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::evaluator::CoreActionEffect;
use super::query::RulesQuery;
use super::token_creation::copy_characteristics;
use super::{EngineFault, ObjectReference};
use crate::state::{
    AffectedSetPolicy, ContinuousEffect, ContinuousLayer, CopiableValues, CopyState, Duration,
    EffectId, EffectKind, EffectState, LayerPart, MagicEventKind, MagicState, ObjectRole,
    ObjectState, RulesSource, Timestamp,
};

/// Work is one copy of the copied values and then one step for each affected
/// permanent.
pub(super) fn plan(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::BecomeCopy {
        affected,
        copied,
        duration,
        retain_ability,
        definition,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let timed = can_end(duration)?;
    let copied = match copied.as_slice() {
        [] => return Ok(()),
        [copied] => copied,
        [_, _, ..] => return Err(EngineFault::InvalidResolutionEffect),
    };
    if affected.is_empty() {
        return Ok(());
    }
    // An object that left its zone gives its last known values (608.2h).
    let mut copied = copied.clone();
    engine
        .resume_information_reference(&mut copied)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let values = copied_values(engine, source, &copied, *retain_ability, *definition)?;
    let timestamp = engine.next_timestamp();
    // The affected permanents are distinct, so only earlier actions can have
    // changed their copy state.
    let planned = planned_copies(sink.mutations);
    for reference in affected {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        if !engine.object(*object).is_some_and(|state| {
            matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) {
            continue;
        }
        let before = copy_after(&planned, engine.object(*object), *object);
        let layer = CopyState {
            copiable: values.clone(),
            copied_from: copied.clone(),
            creator: super::object_provenance::creator_of_copy(engine, &copied),
            established_at: timestamp,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        };
        let after = if timed {
            layer.above(before.as_ref())
        } else {
            layer
        };
        sink.mutations.push(MagicEventKind::CopyStateChanged {
            object: *object,
            before: before.map(Box::new),
            after: Some(Box::new(after)),
        });
        if timed {
            let id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            sink.mutations.push(layer_effect(
                engine,
                &LayerEffect {
                    id,
                    affected: reference.clone(),
                    source: source.source.clone(),
                    controller: source.controller,
                    duration: super::effect_creation::effect_duration(
                        engine,
                        duration.clone(),
                        &source.source,
                        source.controller,
                    ),
                    timestamp,
                    program: source.program,
                },
            ));
        }
    }
    Ok(())
}

/// The effect that keeps one permanent's newest copy layer while its duration
/// lasts.
pub(super) struct LayerEffect {
    pub id: EffectId,
    pub affected: ObjectReference,
    pub source: ObjectReference,
    pub controller: PlayerId,
    pub duration: Duration,
    /// The time the layer began; its removal takes the layer away.
    pub timestamp: Timestamp,
    pub program: ProgramId,
}

/// The removal of this effect ends the copy layer (`end_layers`).
pub(super) fn layer_effect(engine: RulesQuery<'_>, effect: &LayerEffect) -> MagicEventKind {
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect.id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(effect.source.clone()),
        controller: Some(effect.controller),
        created_at: effect.timestamp,
        duration: effect.duration.clone(),
        program: effect.program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![effect.affected.clone()]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Copy,
                operation: BECOME_COPY_EFFECT,
                capture_range: 0..0,
                timestamp: effect.timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: Vec::new(),
    }))
}

/// Only a duration that ends at a turn boundary is admitted: its removal
/// passes through `end_layers`.
fn can_end(duration: &DurationKind) -> Result<bool, EngineFault> {
    match duration {
        DurationKind::Permanent => Ok(false),
        DurationKind::UntilEndOfTurn
        | DurationKind::UntilEndOfCombat
        | DurationKind::UntilNextTurn { .. }
        | DurationKind::UntilNextStep { .. } => Ok(true),
        DurationKind::WhileSource
        | DurationKind::WhileSourceRemainsTapped
        | DurationKind::WhileConditions(_)
        | DurationKind::DuringNextTurn { .. }
        | DurationKind::UntilOccurrence(_) => Err(EngineFault::InvalidResolutionEffect),
    }
}

/// The copiable values of the copied object as the effect starts (707.2b),
/// with the listed exceptions (707.9).
fn copied_values(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    copied: &ObjectReference,
    retain_ability: bool,
    definition: Option<vizier_content_magic::TokenDefId>,
) -> Result<CopiableValues, EngineFault> {
    let object = engine
        .reference_object(copied)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let catalog = engine.pack.catalog();
    let mut values = crate::state::values_to_copy(object, catalog, engine.characteristic_rules)
        .map_err(|_| EngineFault::Characteristics)?;
    if let Some(definition) = definition {
        let token = catalog
            .token(definition)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        copy_characteristics::apply_changes(
            &mut values,
            token,
            catalog,
            engine.characteristic_rules,
        )?;
    }
    if retain_ability {
        let ObjectReference::Live(stack_object) = source.stack_object else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let ability = engine
            .resolution_ability(stack_object)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        values
            .abilities
            .push(printed_ability(catalog, ability.definition));
        values.abilities.sort_by_key(|id| id.index());
    }
    Ok(values)
}

/// "This ability" (CR 707.9a) is the printed ability. A "when you do" ability
/// that resolves is a part of the ability that created it (CR 603.12), so the
/// copy gets that printed creator. Work is linear in the abilities of one face.
fn printed_ability(catalog: &DefinitionCatalog, resolving: AbilityDefId) -> AbilityDefId {
    let Some(created) = catalog.ability(resolving) else {
        return resolving;
    };
    let Some(printed) = catalog.intrinsic_abilities(created.owner) else {
        return resolving;
    };
    if printed.contains(&resolving) {
        return resolving;
    }
    let link = created.link.filter(|link| link.role == REFLEXIVE_LINK_ROLE);
    printed
        .iter()
        .copied()
        .find(|id| {
            catalog.ability(*id).is_some_and(|creator| {
                link.is_some_and(|link| creator.link.is_some_and(|own| own.group == link.group))
                    || creator
                        .resolution_payment
                        .as_ref()
                        .and_then(|payment| payment.cost.reflexive_ordinal())
                        == Some(created.ordinal)
            })
        })
        .unwrap_or(resolving)
}

/// The last copy state that the planned events give each object.
fn planned_copies(events: &[MagicEventKind]) -> BTreeMap<ObjectId, Option<CopyState>> {
    events
        .iter()
        .filter_map(|event| {
            let MagicEventKind::CopyStateChanged { object, after, .. } = event else {
                return None;
            };
            Some((*object, after.as_deref().cloned()))
        })
        .collect()
}

/// The copy state of an object after the planned events.
fn copy_after(
    planned: &BTreeMap<ObjectId, Option<CopyState>>,
    current: Option<&ObjectState>,
    object: ObjectId,
) -> Option<CopyState> {
    if let Some(after) = planned.get(&object) {
        return after.clone();
    }
    current?
        .representation
        .card_like()?
        .copy
        .as_deref()
        .cloned()
}

/// Append the copy state changes for the copy effects that `events` removes
/// from index `first` on (514.2, 611.2a). `state` is the state that `events`
/// apply to.
pub(super) fn end_layers(state: &MagicState, events: &mut Vec<MagicEventKind>, first: usize) {
    let mut ended: BTreeMap<ObjectId, Vec<Timestamp>> = BTreeMap::new();
    for event in events.iter().skip(first) {
        let MagicEventKind::EffectRemoved { before, .. } = event else {
            continue;
        };
        let EffectKind::Continuous(continuous) = &before.kind else {
            continue;
        };
        let AffectedSetPolicy::Locked(objects) = &continuous.affected else {
            continue;
        };
        for part in &continuous.parts {
            if part.operation != BECOME_COPY_EFFECT || part.layer != ContinuousLayer::Copy {
                continue;
            }
            for reference in objects {
                if let ObjectReference::Live(object) = reference {
                    ended.entry(*object).or_default().push(part.timestamp);
                }
            }
        }
    }
    let planned = planned_copies(events);
    for (object, ended) in ended {
        let before = copy_after(&planned, state.objects().get(object), object);
        let Some(before) = before else {
            continue;
        };
        let after = before.without(&ended);
        if after.as_ref() != Some(&before) {
            events.push(MagicEventKind::CopyStateChanged {
                object,
                before: Some(Box::new(before)),
                after: after.map(Box::new),
            });
        }
    }
}
