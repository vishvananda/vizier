//! Reconstructs exported effects for an independently constructed root. The
//! caller owns every identity binding and stages the returned records together,
//! so the production reducer validates the whole group at once.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use crate::state::{
    EffectId, EffectState, ObjectReference, RulesSource, Timestamp, TurnId, TurnIdRef,
};
use crate::{
    MagicEngine, SemanticCostSource, SemanticEffectHandle, SemanticEffectState, SemanticEvent,
    SemanticObjectReference, SemanticTimestamp, SemanticTurn, SimulationError,
};
use vizier_core::EventSeq;

/// Local identities for one constructed root. Every graph identity an effect
/// uses must bind; a binding the caller cannot supply rejects reconstruction.
pub trait SemanticEffectBinder {
    /// # Errors
    /// Rejects a reference with no local binding.
    fn object(
        &mut self,
        value: &SemanticObjectReference,
    ) -> Result<ObjectReference, SimulationError>;
    /// # Errors
    /// Rejects a source with no local binding.
    fn source(&mut self, value: &SemanticCostSource) -> Result<RulesSource, SimulationError>;
    /// # Errors
    /// Rejects a timestamp with no local anchor.
    fn timestamp(&mut self, value: SemanticTimestamp) -> Result<Timestamp, SimulationError>;
    /// # Errors
    /// Rejects a turn with no local anchor.
    fn turn(&mut self, value: SemanticTurn) -> Result<TurnId, SimulationError>;
    /// # Errors
    /// Rejects an event with no local anchor.
    fn event(&mut self, value: SemanticEvent) -> Result<EventSeq, SimulationError>;
}

/// Maps every exported effect to a local record in the engine's active scope,
/// allocating local effect identities in graph order and binding dependencies
/// to them. Stage the records in one transaction; effects are not evaluated,
/// renewed or replayed from their causes.
///
/// # Errors
/// Rejects a missing binding, a dependency outside the group or an exhausted
/// local effect arena. The production reducer still validates the records.
pub fn reconstruct_effects(
    engine: &MagicEngine,
    effects: &[SemanticEffectState],
    binder: &mut impl SemanticEffectBinder,
) -> Result<Vec<EffectState>, SimulationError> {
    let ids = engine
        .state
        .effects()
        .next_ids(effects.len())
        .map_err(|_| SimulationError::WorkBudget)?;
    let handles = effects
        .iter()
        .map(|effect| effect.id)
        .zip(ids)
        .collect::<BTreeMap<_, _>>();
    if handles.len() != effects.len() {
        return Err(SimulationError::InvalidObservation);
    }
    let scope = (engine.state.active_game_id(), engine.active_flow_id());
    effects
        .iter()
        .map(|effect| local_effect(effect, binder, &handles, scope, engine))
        .collect()
}

fn local_effect(
    effect: &SemanticEffectState,
    binder: &mut impl SemanticEffectBinder,
    handles: &BTreeMap<SemanticEffectHandle, EffectId>,
    (game, flow): (crate::state::GameInstanceId, crate::state::FlowId),
    engine: &MagicEngine,
) -> Result<EffectState, SimulationError> {
    use crate::game::schedule::registered_turn;

    let catalog = engine.pack.catalog();
    let SemanticEffectState {
        id,
        game: (),
        flow: scope,
        source,
        controller,
        created_at,
        duration,
        program,
        kind,
        captured,
    } = effect;
    if let crate::state::EffectKind::Scheduled(scheduled) = kind
        && (!crate::game::effect_capture_layout::scheduled_layout(scheduled)
            .is_some_and(|layout| layout.matches(captured))
            || !crate::game::effect_capture_layout::linked_set_producer_matches(
                catalog, *program, scheduled, captured,
            ))
    {
        return Err(SimulationError::InvalidObservation);
    }
    if let crate::state::EffectKind::DelayedTrigger(delayed) = kind
        && (!crate::game::effect_capture_layout::delayed_registration_disclosable(
            catalog, *program, delayed, captured,
        ) || !crate::game::effect_capture_layout::registration_source_matches(
            catalog,
            *program,
            delayed,
            match source {
                crate::SemanticCostSource::Object(reference) => Some(reference),
                crate::SemanticCostSource::Ability(_)
                | crate::SemanticCostSource::Rule(_)
                | crate::SemanticCostSource::Format(_) => None,
            },
            captured,
        ))
    {
        return Err(SimulationError::InvalidObservation);
    }
    if let crate::state::EffectKind::Query(query) = kind {
        if crate::game::effect_capture_layout::query_layouts(query).is_none() {
            return Err(SimulationError::IncompleteKnowledge);
        }
        if !crate::game::effect_capture_layout::query_captures_match(query, captured) {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let dependency = |handle: &SemanticEffectHandle| {
        handles
            .get(handle)
            .copied()
            .ok_or(SimulationError::IncompleteKnowledge)
    };
    let duration = local_duration(duration, binder, (game, flow))?;
    let kind = {
        let mut timestamps = BTreeMap::new();
        let mut events = BTreeMap::new();
        if let crate::state::EffectKind::Continuous(continuous) = kind {
            for part in &continuous.parts {
                timestamps.insert(part.timestamp, binder.timestamp(part.timestamp)?);
            }
        }
        if let crate::state::EffectKind::Scheduled(scheduled) = kind {
            events.insert(scheduled.armed_at, binder.event(scheduled.armed_at)?);
        }
        kind.try_map_references(
            |reference| binder.object(reference),
            |time| {
                timestamps
                    .get(time)
                    .copied()
                    .ok_or(SimulationError::InvalidObservation)
            },
            dependency,
            |event| {
                events
                    .get(event)
                    .copied()
                    .ok_or(SimulationError::InvalidObservation)
            },
        )?
    };
    let mut captured = captured
        .iter()
        .map(|value| {
            if let crate::state::TypedValue::Component(component) = value {
                return crate::game::analysis::semantic_companion::restore(
                    engine,
                    component,
                    |reference| binder.object(reference),
                )
                .map(crate::state::TypedValue::Component);
            }
            value.try_map_references(
                |reference| binder.object(reference),
                |_| Err(SimulationError::InvalidObservation),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    if matches!(&kind, crate::state::EffectKind::Query(query) if query.query == crate::game::plot::PLOT_CAST || query.query == crate::game::warp::WARP_PERMISSION)
    {
        let crate::state::TypedValue::Integer(turn) = captured[1] else {
            return Err(SimulationError::InvalidObservation);
        };
        let semantic = SemanticTurn(
            u64::try_from(turn.get()).map_err(|_| SimulationError::InvalidObservation)?,
        );
        let turn = binder.turn(semantic)?;
        captured[1] = crate::state::TypedValue::Integer(vizier_core::CheckedI64::new(
            i64::try_from(turn.0).map_err(|_| SimulationError::WorkBudget)?,
        ));
    }
    let local_created_at = binder.timestamp(*created_at)?;
    if let crate::state::EffectKind::DelayedTrigger(delayed) = &kind
        && registered_turn::is_ability(catalog, delayed.ability)
    {
        let semantic = registered_turn::captured_timestamp(&captured)
            .ok_or(SimulationError::InvalidObservation)?;
        let local = binder.timestamp(SemanticTimestamp(semantic.0))?;
        if local > local_created_at {
            return Err(SimulationError::InvalidObservation);
        }
        captured[1] = registered_turn::timestamp_value(local).ok_or(SimulationError::WorkBudget)?;
    }
    let local = EffectState {
        id: dependency(id)?,
        game,
        flow: scope.map(|()| flow),
        source: binder.source(source)?,
        controller: *controller,
        created_at: local_created_at,
        duration,
        program: *program,
        kind,
        captured,
    };
    if local.source == RulesSource::Rule(crate::game::companion::RULE)
        && crate::game::companion::validated_component(engine.rules_query(), &local).is_none()
    {
        return Err(SimulationError::InvalidObservation);
    }
    if !crate::game::effect_creation::borrowed::valid(catalog, &local) {
        return Err(SimulationError::InvalidObservation);
    }
    if !crate::game::player_rule_effect::valid_direction(engine.rules_query(), &local)
        || !crate::game::regeneration_reflexive::validate(engine.rules_query(), &local)
        || !crate::game::schedule::arrivals::valid_registration(engine.rules_query(), &local)
        || !crate::game::schedule::predecessor::valid_registration(engine.rules_query(), &local)
        || !crate::game::loss_replacement::validate(engine.rules_query(), &local)
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(local)
}

/// Maps a graph duration into the active scope through the binder.
pub(super) fn local_duration(
    duration: &crate::SemanticDuration,
    binder: &mut impl SemanticEffectBinder,
    scope: (crate::state::GameInstanceId, crate::state::FlowId),
) -> Result<crate::state::Duration, SimulationError> {
    local_duration_with(duration, binder, scope, SemanticEffectBinder::object)
}

pub(super) fn local_duration_with<B: SemanticEffectBinder>(
    duration: &crate::SemanticDuration,
    binder: &mut B,
    (game, flow): (crate::state::GameInstanceId, crate::state::FlowId),
    mut object: impl FnMut(&mut B, &SemanticObjectReference) -> Result<ObjectReference, SimulationError>,
) -> Result<crate::state::Duration, SimulationError> {
    let mut turns = Vec::new();
    if let crate::state::Duration::ForecastReveal { scope, .. }
    | crate::state::Duration::UntilOccurrence { scope, .. }
    | crate::state::Duration::UntilEndOfTurn(scope)
    | crate::state::Duration::UntilEndOfCombat(scope) = duration
    {
        turns.push(scope.turn);
    }
    if let crate::state::Duration::UntilNextTurn { created_during, .. }
    | crate::state::Duration::DuringNextTurn { created_during, .. }
    | crate::state::Duration::UntilNextStep { created_during, .. } = duration
    {
        turns.push(*created_during);
    }
    let turn = turns.first().map(|turn| binder.turn(*turn)).transpose()?;
    let epoch = match duration {
        crate::state::Duration::WhileSourceRemainsTapped {
            tap_state_epoch, ..
        } => Some(binder.timestamp(*tap_state_epoch)?),
        crate::state::Duration::Permanent
        | crate::state::Duration::UntilEndOfTurn(_)
        | crate::state::Duration::UntilEndOfCombat(_)
        | crate::state::Duration::UntilNextTurn { .. }
        | crate::state::Duration::UntilNextStep { .. }
        | crate::state::Duration::UntilControllerUntap(_)
        | crate::state::Duration::WhileSource(_)
        | crate::state::Duration::WhileSourceControlled(_)
        | crate::state::Duration::DuringNextTurn { .. }
        | crate::state::Duration::ForecastReveal { .. }
        | crate::state::Duration::MiracleReveal { .. }
        | crate::state::Duration::UntilEvent(_)
        | crate::state::Duration::UntilOccurrence { .. }
        | crate::state::Duration::Uses(_) => None,
    };
    let event = match duration {
        crate::state::Duration::UntilEvent(event) => Some(binder.event(*event)?),
        crate::state::Duration::Permanent
        | crate::state::Duration::UntilEndOfTurn(_)
        | crate::state::Duration::UntilEndOfCombat(_)
        | crate::state::Duration::UntilNextTurn { .. }
        | crate::state::Duration::UntilNextStep { .. }
        | crate::state::Duration::UntilControllerUntap(_)
        | crate::state::Duration::WhileSource(_)
        | crate::state::Duration::WhileSourceControlled(_)
        | crate::state::Duration::DuringNextTurn { .. }
        | crate::state::Duration::ForecastReveal { .. }
        | crate::state::Duration::MiracleReveal { .. }
        | crate::state::Duration::WhileSourceRemainsTapped { .. }
        | crate::state::Duration::UntilOccurrence { .. }
        | crate::state::Duration::Uses(_) => None,
    };
    duration.try_map_references(
        |reference| object(binder, reference),
        |_| epoch.ok_or(SimulationError::InvalidObservation),
        |_| event.ok_or(SimulationError::InvalidObservation),
        |(), (), _| {
            Ok(TurnIdRef {
                game,
                flow,
                turn: turn.ok_or(SimulationError::InvalidObservation)?,
            })
        },
    )
}
