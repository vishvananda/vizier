//! Effects of every family in the recipient graph. Each field passes its
//! production permission owner, and an effect that cannot be disclosed rejects
//! the graph.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;
use std::collections::BTreeMap;

use super::Closure;
use crate::game::analysis::semantic_costs::PaymentEvents;
use crate::game::analysis::semantic_history::History;
use crate::state::{
    ContinuousEffect, EffectId, EffectKind, EffectState, TypedValue, interception_captures_match,
    interception_layout,
};
use crate::{
    MagicEngine, SemanticCostSource, SemanticDuration, SemanticEvent, SemanticObjectReference,
    SemanticTimestamp, SimulationError,
};

const MAX_GRAPH_EFFECTS: usize = 1024;
const MAX_EFFECT_CAPTURES: usize = 1024;

#[path = "semantic_exile_permissions.rs"]
mod exile_permissions;

/// Graph-local effect identity, dense in creation order. Never an arena slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticEffectHandle(pub u64);

pub type SemanticEffectKind =
    EffectKind<SemanticObjectReference, SemanticTimestamp, SemanticEffectHandle, SemanticEvent>;

/// Unit game and flow fields mean the graph's active scope.
pub type SemanticEffectState = EffectState<
    SemanticEffectHandle,
    (),
    (),
    SemanticCostSource,
    SemanticTimestamp,
    SemanticDuration,
    SemanticEffectKind,
    TypedValue<SemanticObjectReference, crate::SemanticComponentReference>,
>;

/// Exports the active game's effects in creation order. Effects of a suspended
/// game belong to that game's own graph.
pub(super) fn export(
    closure: &mut Closure<'_>,
    history: &mut History,
    events: &mut PaymentEvents,
) -> Result<Vec<SemanticEffectState>, SimulationError> {
    let engine = closure.engine;
    let selected = selected(engine)?;
    let handles = handles(&selected);
    selected
        .into_iter()
        .map(|(id, effect)| map(closure, (history, &mut *events), &handles, id, &effect))
        .collect()
}

/// The same graph-local identities used by effect export, without mapping
/// captures. Payment actions need this only when an effect is offered as mana.
pub(in crate::game::analysis) fn effect_handles(
    engine: &MagicEngine,
) -> Result<BTreeMap<EffectId, SemanticEffectHandle>, SimulationError> {
    Ok(handles(&selected(engine)?))
}

fn selected(
    engine: &MagicEngine,
) -> Result<Vec<(EffectId, Cow<'_, EffectState>)>, SimulationError> {
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let mut selected = Vec::new();
    let mut examined = 0;
    for (id, effect) in engine.state.effects().iter() {
        if effect.game != game {
            continue;
        }
        examined += 1;
        if examined > MAX_GRAPH_EFFECTS {
            return Err(SimulationError::WorkBudget);
        }
        if effect.flow.is_some_and(|value| value != flow) {
            return Err(SimulationError::IncompleteKnowledge);
        }
        if let Some(effect) = exile_permissions::project(engine, effect)? {
            selected.push((
                id,
                super::super::semantic_scheduled_cards::project(engine, effect)?,
            ));
        }
    }
    // Creation time orders effects; allocation breaks ties between effects
    // created together, which the allocator numbers in creation order.
    selected.sort_by_key(|(id, effect)| (effect.created_at, *id));
    Ok(selected)
}

fn handles(
    selected: &[(EffectId, Cow<'_, EffectState>)],
) -> BTreeMap<EffectId, SemanticEffectHandle> {
    selected
        .iter()
        .zip(1..)
        .map(|((id, _), handle)| (*id, SemanticEffectHandle(handle)))
        .collect()
}

fn map(
    closure: &mut Closure<'_>,
    (history, events): (&mut History, &mut PaymentEvents),
    handles: &BTreeMap<EffectId, SemanticEffectHandle>,
    id: EffectId,
    effect: &EffectState,
) -> Result<SemanticEffectState, SimulationError> {
    use crate::game::schedule::registered_turn;

    match &effect.kind {
        EffectKind::Continuous(continuous) => {
            if !crate::game::effect_creation::borrowed::valid(closure.engine.pack.catalog(), effect)
            {
                return Err(SimulationError::InvalidObservation);
            }
            validate_captures(closure.engine, continuous, &effect.captured)?;
        }
        kind @ (EffectKind::Replacement(_) | EffectKind::Prevention(_)) => {
            if interception_layout(kind).is_none() {
                return Err(SimulationError::IncompleteKnowledge);
            }
            if !interception_captures_match(kind, &effect.captured) {
                return Err(SimulationError::InvalidObservation);
            }
        }
        EffectKind::Query(query) => {
            if crate::game::effect_capture_layout::query_layouts(query).is_none() {
                return Err(SimulationError::IncompleteKnowledge);
            }
            if !crate::game::effect_capture_layout::query_captures_match(query, &effect.captured) {
                return Err(SimulationError::InvalidObservation);
            }
        }
        EffectKind::DelayedTrigger(delayed) => {
            if !crate::game::effect_capture_layout::delayed_registration_disclosable(
                closure.engine.pack.catalog(),
                effect.program,
                delayed,
                &effect.captured,
            ) || !crate::game::effect_capture_layout::registration_source_matches(
                closure.engine.pack.catalog(),
                effect.program,
                delayed,
                match &effect.source {
                    crate::state::RulesSource::Object(reference) => Some(reference),
                    crate::state::RulesSource::Ability(_)
                    | crate::state::RulesSource::Rule(_)
                    | crate::state::RulesSource::Format(_) => None,
                },
                &effect.captured,
            ) {
                return Err(SimulationError::IncompleteKnowledge);
            }
        }
        EffectKind::Scheduled(scheduled) => {
            let Some(layout) = crate::game::effect_capture_layout::scheduled_layout(scheduled)
            else {
                return Err(SimulationError::IncompleteKnowledge);
            };
            if !layout.matches(&effect.captured)
                || !crate::game::effect_capture_layout::linked_set_producer_matches(
                    closure.engine.pack.catalog(),
                    effect.program,
                    scheduled,
                    &effect.captured,
                )
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
    }
    let engine = closure.engine;
    if !crate::game::player_rule_effect::valid_direction(engine.rules_query(), effect)
        || !crate::game::regeneration_reflexive::validate(engine.rules_query(), effect)
        || !crate::game::schedule::arrivals::valid_registration(engine.rules_query(), effect)
        || !crate::game::schedule::predecessor::valid_registration(engine.rules_query(), effect)
        || !crate::game::loss_replacement::validate(engine.rules_query(), effect)
    {
        return Err(SimulationError::InvalidObservation);
    }
    let source = closure.cost_source(&effect.source)?;
    let duration = super::super::semantic_designations::duration(
        engine,
        &effect.duration,
        history,
        |reference| closure.reference(reference),
    )?;
    let created_at = history.timestamp(effect.created_at)?;
    let kind = effect.kind.try_map_references(
        |reference| closure.reference(reference),
        |timestamp| history.timestamp(*timestamp),
        |dependency| {
            handles
                .get(dependency)
                .copied()
                .ok_or(SimulationError::IncompleteKnowledge)
        },
        |event| events.bind(*event),
    )?;
    let handle = handles[&id];
    let mut components = BTreeMap::new();
    for value in &effect.captured {
        if let TypedValue::Component(component) = value {
            components.insert(
                *component,
                crate::game::analysis::semantic_companion::export(
                    engine,
                    *component,
                    |reference| closure.reference(reference),
                )?,
            );
        }
    }
    let mut mapped = effect.try_map_parts(
        |_, _, flow| Ok((handle, (), flow.map(|_| ()))),
        |_| Ok(source),
        |_| Ok(created_at),
        |_| Ok(duration.clone()),
        |_| Ok(kind.clone()),
        |value| {
            value.try_map_references(
                |reference| closure.reference(reference),
                |component| {
                    components
                        .get(component)
                        .cloned()
                        .ok_or(SimulationError::InvalidObservation)
                },
            )
        },
    )?;
    if matches!(&effect.kind, EffectKind::Query(query) if query.query == crate::game::plot::PLOT_CAST || query.query == crate::game::warp::WARP_PERMISSION)
    {
        let TypedValue::Integer(turn) = effect.captured[1] else {
            return Err(SimulationError::InvalidObservation);
        };
        let native = crate::state::TurnId(
            u64::try_from(turn.get()).map_err(|_| SimulationError::InvalidObservation)?,
        );
        let turn = history.turn(native)?;
        mapped.captured[1] = TypedValue::Integer(vizier_core::CheckedI64::new(
            i64::try_from(turn.0).map_err(|_| SimulationError::WorkBudget)?,
        ));
    }
    if let EffectKind::DelayedTrigger(delayed) = &effect.kind
        && registered_turn::is_ability(engine.pack.catalog(), delayed.ability)
    {
        let start = registered_turn::captured_timestamp(&effect.captured)
            .filter(|start| *start <= effect.created_at)
            .ok_or(SimulationError::InvalidObservation)?;
        mapped.captured[1] =
            registered_turn::timestamp_value(crate::state::Timestamp(history.timestamp(start)?.0))
                .ok_or(SimulationError::WorkBudget)?;
    }
    Ok(mapped)
}

/// Every part's operands must match its registered operation. Captures must
/// belong to a part or bind a locked affected object; unexplained values may
/// be private. Production retains a targeted grant's object capture even
/// when its only part reads the keyword capture.
fn validate_captures(
    engine: &MagicEngine,
    effect: &ContinuousEffect,
    captured: &[TypedValue],
) -> Result<(), SimulationError> {
    if captured.len() > MAX_EFFECT_CAPTURES || effect.parts.len() > MAX_EFFECT_CAPTURES {
        return Err(SimulationError::WorkBudget);
    }
    let mut explained = vec![false; captured.len()];
    let selector = |value: &TypedValue| {
        matches!((&effect.affected, value),
        (crate::state::AffectedSetPolicy::Locked(affected), TypedValue::Object(reference))
            if affected.contains(reference))
    };
    for part in &effect.parts {
        let operation = engine
            .characteristic_rules
            .effect_operation(part.operation)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let values = part
            .captures(captured)
            .ok_or(SimulationError::InvalidObservation)?;
        operation
            .validate_part_capture_shape(&effect.affected, values)
            .map_err(|_| SimulationError::InvalidObservation)?;
        let range = usize::from(part.capture_range.start)..usize::from(part.capture_range.end);
        explained[range].fill(true);
    }
    if explained
        .iter()
        .zip(captured)
        .any(|(explained, value)| !*explained && !selector(value))
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{
        AffectedSetPolicy, ContinuousLayer, EffectKindId, LayerPart, ObjectReference, Timestamp,
        ZoneKind,
    };
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn selector_captures_require_the_exact_locked_affected_object() {
        let pack = crate::game::test_support::supported_playtest_pack();
        let forest = pack.id_for_name("Forest").unwrap();
        let engine = MagicEngine::new_with_opening_hands(
            MatchId([199; 16]),
            [199; 32],
            pack,
            [
                (PlayerId(1), vec![forest; 2]),
                (PlayerId(2), vec![forest; 2]),
            ],
            1,
        )
        .unwrap();
        let target = ObjectReference::Live(
            engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0],
        );
        let other = ObjectReference::Live(
            engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0],
        );
        let mut effect = ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![target.clone()]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation: EffectKindId(4),
                capture_range: 1..2,
                timestamp: Timestamp(1),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        };
        let keyword =
            TypedValue::KeywordAbility(vizier_content_magic::KeywordAbilityId::from_index(13));
        let captures = vec![TypedValue::Object(target.clone()), keyword.clone()];
        assert_eq!(validate_captures(&engine, &effect, &captures), Ok(()));
        for unexplained in [
            TypedValue::Object(other.clone()),
            TypedValue::Player(PlayerId(1)),
            TypedValue::Integer(7.into()),
        ] {
            assert_eq!(
                validate_captures(&engine, &effect, &[unexplained, keyword.clone()]),
                Err(SimulationError::InvalidObservation)
            );
        }
        effect.affected = AffectedSetPolicy::Locked(Vec::new());
        assert_eq!(
            validate_captures(&engine, &effect, &captures),
            Err(SimulationError::InvalidObservation)
        );
        effect.parts[0].operation =
            crate::game::lingering_static::SET_POWER_TOUGHNESS_TO_MANA_VALUE_EFFECT;
        effect.parts[0].capture_range = 0..1;
        effect.affected = AffectedSetPolicy::Locked(vec![target.clone()]);
        assert_eq!(
            validate_captures(&engine, &effect, &[TypedValue::Object(target)]),
            Ok(())
        );
        for unrelated in [
            TypedValue::Object(other),
            TypedValue::Player(PlayerId(1)),
            TypedValue::Integer(5.into()),
        ] {
            assert_eq!(
                validate_captures(&engine, &effect, &[unrelated]),
                Err(SimulationError::InvalidObservation)
            );
        }
        effect.affected = AffectedSetPolicy::Dynamic(crate::state::SelectorId(1));
        assert_eq!(
            validate_captures(&engine, &effect, &captures),
            Err(SimulationError::InvalidObservation)
        );
    }
}
