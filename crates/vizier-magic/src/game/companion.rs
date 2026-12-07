//! CR 702.139: a pregame choice grants one paid special action in this game.
use super::command::BoundaryPlan;
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, SetupError};
use crate::state::{
    CardComponentId, ComponentOrigin, Duration, EffectId, EffectKind, EffectState, MagicEventKind,
    PhaseKind, RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue,
};
use vizier_core::PlayerId;

pub(super) const RULE: RuleTag = RuleTag(702_139);

#[cfg(test)]
#[path = "companion_tests.rs"]
pub(crate) mod tests;

/// Selections are sideboard positions, supplied before shuffling or dealing.
/// The format minimum is independent of the submitted deck's actual size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionSelection {
    pub choices: Vec<(PlayerId, u32)>,
    pub minimum_deck_size: usize,
}

pub(super) fn install(
    engine: &mut MagicEngine,
    selection: &CompanionSelection,
) -> Result<(), SetupError> {
    let mut seen = std::collections::BTreeSet::new();
    // Validate the complete declaration before modifying the private setup.
    let mut selected = Vec::new();
    for (player, slot) in &selection.choices {
        if !seen.insert(*player)
            || engine.state.effects().iter().any(|(_, effect)| {
                effect.source == RulesSource::Rule(RULE) && effect.controller == Some(*player)
            })
        {
            return Err(SetupError::InvalidCompanion);
        }
        let owner = engine.player(*player).ok_or(SetupError::InvalidCompanion)?;
        let component = *owner
            .outside_game
            .get(*slot as usize)
            .ok_or(SetupError::InvalidCompanion)?;
        let definition = engine
            .component_definition(component)
            .ok_or(SetupError::InvalidCompanion)?;
        let (program, condition) = engine
            .pack
            .abilities(definition)
            .into_iter()
            .find_map(|ability| {
                if !ability
                    .active_zones
                    .zones
                    .contains(&vizier_content_magic::AbilityZone::Sideboard)
                {
                    return None;
                }
                let program = ability.primary_program()?;
                Some((
                    program,
                    vizier_content_magic::decode_companion(
                        engine.pack.catalog().program(program)?,
                    )?,
                ))
            })
            .ok_or(SetupError::InvalidCompanion)?;
        let seat = engine
            .state
            .participants
            .seats
            .iter()
            .find(|seat| seat.player == *player)
            .ok_or(SetupError::InvalidCompanion)?
            .seat;
        let main = engine
            .state
            .components
            .iter()
            .filter_map(|(_, card)| {
                matches!(card.origin, ComponentOrigin::Deck { seat: origin, .. } if origin == seat)
                    .then_some(card.definition)
            })
            .collect::<Vec<_>>();
        if !engine
            .pack
            .companion_deck_satisfies(&condition, &main, selection.minimum_deck_size)
            .map_err(|_| SetupError::InvalidCompanion)?
        {
            return Err(SetupError::InvalidCompanion);
        }
        selected.push((*player, component, program));
    }
    let game = engine.state.active_game_id();
    for (player, component, program) in selected {
        let timestamp = engine.state.next_timestamp;
        engine
            .state
            .effects_mut()
            .insert_with(|id| EffectState {
                id,
                game,
                flow: None,
                source: RulesSource::Rule(RULE),
                controller: Some(player),
                created_at: timestamp,
                duration: Duration::Permanent,
                program,
                kind: EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Permission,
                    query: RULE,
                    predicate: None,
                    priority: 0,
                }),
                captured: vec![TypedValue::Component(component)],
            })
            .map_err(SetupError::Arena)?;
    }
    Ok(())
}

pub(super) fn component(effect: &EffectState) -> Option<CardComponentId> {
    if effect.source != RulesSource::Rule(RULE) || effect.duration != Duration::Permanent {
        return None;
    }
    let EffectKind::Query(query) = &effect.kind else {
        return None;
    };
    if query.kind != RuleQueryKind::Permission
        || query.query != RULE
        || query.predicate.is_some()
        || query.priority != 0
    {
        return None;
    }
    let [TypedValue::Component(component)] = effect.captured.as_slice() else {
        return None;
    };
    Some(*component)
}

pub(super) fn payment(
    query: RulesQuery<'_>,
    id: EffectId,
) -> Option<(EffectState, CardComponentId)> {
    let effect = query.effect(id)?;
    let component = validated_component(query, effect)?;
    let player = effect.controller?;
    let flow = query.active_flow();
    if flow.turn.player.id() != player
        || !matches!(
            flow.turn.phase,
            PhaseKind::PrecombatMain | PhaseKind::PostcombatMain
        )
        || !query.stack_objects().is_empty()
        || !query
            .active_game()
            .players
            .get(&player)?
            .outside_game
            .contains(&component)
    {
        return None;
    }
    Some((effect.clone(), component))
}

/// Bind a declaration to the printed ability of the exact outside card.
/// Recipient roots must not synthesize an entitlement for an arbitrary card.
pub(in crate::game) fn validated_component(
    query: RulesQuery<'_>,
    effect: &EffectState,
) -> Option<CardComponentId> {
    let component = component(effect)?;
    if effect.flow.is_some()
        || !query
            .player(effect.controller?)?
            .outside_game
            .contains(&component)
    {
        return None;
    }
    let definition = query.component_definition(component)?;
    query
        .pack
        .abilities(definition)
        .into_iter()
        .any(|ability| {
            ability.primary_program() == Some(effect.program)
                && ability
                    .active_zones
                    .zones
                    .contains(&vizier_content_magic::AbilityZone::Sideboard)
                && query
                    .pack
                    .catalog()
                    .program(effect.program)
                    .and_then(vizier_content_magic::decode_companion)
                    .is_some()
        })
        .then_some(component)
}

/// Stage the existing source/payment plan first, then use the canonical outside
/// entry and knowledge planners on that exact resulting state. No guessed IDs.
pub(super) fn complete_plan(
    engine: &MagicEngine,
    player: PlayerId,
    component: CardComponentId,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    let mut preview = engine.clone();
    preview.state = engine.preview_rule_boundary(&engine.state, RULE, plan.clone())?;
    let mut events = Vec::new();
    super::outside_game_entry::append(&preview, &mut events, player, component)?;
    let object = events
        .iter()
        .find_map(|event| match event {
            MagicEventKind::ObjectCreated { object, .. } => Some(object.id),
            _ => None,
        })
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let entry = BoundaryPlan {
        before: events.clone(),
        ..BoundaryPlan::default()
    };
    preview.state = preview.preview_rule_boundary(&preview.state, RULE, entry)?;
    let viewers = preview
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    events.extend(super::knowledge::objects_mutations(
        &preview,
        &RulesSource::Rule(RULE),
        &viewers,
        &[object],
    )?);
    plan.after.extend(events);
    Ok(())
}
