//! Immediate multiplayer departure cleanup (CR 800.4a), shared by all losses.

use std::collections::{BTreeMap, BTreeSet};

use super::EngineFault;
use crate::state::{
    AffectedSetPolicy, CharacteristicRules, CombatStage, ContinuousEffect, EffectId, EffectKind,
    EffectState, GameInstanceId, GameInstanceStatus, LayerPart, MagicEventKind, MagicState,
    MatchStatus, ObjectReference, ObjectRole, PartAffectedSet, PlayerParticipation, PriorityState,
    RegionPlacement, RuleTag, StepKind, TurnPlayer, TypedValue, ZoneChangeContext,
    ZoneChangeRequest, ZoneKind, derive_controller, player_is_playing, propose_zone_changes,
};
use vizier_core::{PlayerId, StateRevision};

use crate::game::dungeon::departure as dungeon;

pub(super) const RULE: RuleTag = RuleTag(800_004);

#[derive(Clone, Copy)]
pub(super) enum DeparturePhase {
    OwnedObjects,
    ControlEffects,
    NoncardStackObjects,
    RemainingControl,
    PriorityAndTriggers,
}

pub(super) const PHASES: [DeparturePhase; 5] = [
    DeparturePhase::OwnedObjects,
    DeparturePhase::ControlEffects,
    DeparturePhase::NoncardStackObjects,
    DeparturePhase::RemainingControl,
    DeparturePhase::PriorityAndTriggers,
];

pub(super) fn departures(
    events: &[MagicEventKind],
) -> BTreeMap<GameInstanceId, BTreeSet<PlayerId>> {
    let mut departed = BTreeMap::new();
    for event in events {
        if let MagicEventKind::ParticipationChanged {
            game,
            player,
            before: PlayerParticipation::Playing,
            after,
        } = event
            && !matches!(after, PlayerParticipation::Playing)
        {
            departed
                .entry(*game)
                .or_insert_with(BTreeSet::new)
                .insert(*player);
        }
    }
    departed
}

pub(super) fn mutations(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    game: GameInstanceId,
    departed: &BTreeSet<PlayerId>,
    phase: DeparturePhase,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let instance = state
        .instances
        .get(game)
        .ok_or(EngineFault::DecisionRouting)?;
    // No game actions follow a terminal result. A two-player concession ends
    // the game immediately; a surviving multiplayer game performs this cleanup.
    if !matches!(state.status, MatchStatus::InProgress)
        || !matches!(instance.status, GameInstanceStatus::Running)
    {
        return Ok(Vec::new());
    }
    match phase {
        DeparturePhase::ControlEffects => return control_effects(state, rules, game, departed),
        DeparturePhase::PriorityAndTriggers => return priority_and_triggers(state, game, departed),
        _ => {}
    }
    let mut requests = Vec::new();
    for (id, object) in state
        .objects()
        .iter()
        .filter(|(_, object)| object.game == game)
    {
        let region = instance
            .regions
            .get(object.location.region)
            .ok_or(EngineFault::ZoneChange)?;
        let request = match phase {
            DeparturePhase::OwnedObjects => (region.kind != ZoneKind::Ante
                && super::query::owner(state, id).is_some_and(|owner| departed.contains(&owner)))
            .then_some(ZoneChangeRequest::retire(id)),
            DeparturePhase::NoncardStackObjects | DeparturePhase::RemainingControl => {
                if !derive_controller(state, pack.catalog(), rules, id)
                    .map_err(|_| EngineFault::Characteristics)?
                    .is_some_and(|controller| departed.contains(&controller))
                {
                    continue;
                }
                if matches!(phase, DeparturePhase::NoncardStackObjects) {
                    (region.kind == ZoneKind::Stack
                        && !object.representation.card_like().is_some_and(|card| {
                            matches!(
                                card.substrate,
                                crate::state::CardSubstrate::Components { .. }
                            )
                        }))
                    .then_some(ZoneChangeRequest::retire(id))
                } else {
                    let exile = instance
                        .regions
                        .iter()
                        .find_map(|(id, region)| {
                            (region.kind == ZoneKind::Exile).then_some(
                                crate::state::ObjectLocation {
                                    region: id,
                                    container: None,
                                },
                            )
                        })
                        .ok_or(EngineFault::ZoneChange)?;
                    Some(ZoneChangeRequest::move_to(
                        id,
                        game,
                        exile,
                        RegionPlacement::Top,
                        ObjectRole::ZoneCard,
                    ))
                }
            }
            DeparturePhase::ControlEffects | DeparturePhase::PriorityAndTriggers => unreachable!(),
        };
        requests.extend(request);
    }
    let mut removals = Vec::new();
    if matches!(phase, DeparturePhase::OwnedObjects) {
        let address = state
            .active_or_enclosing_flow(game)
            .ok_or(EngineFault::ZoneChange)?
            .address();
        let query = super::query::RulesQuery::for_flow(state, address, pack, rules)
            .map_err(|_| EngineFault::ZoneChange)?;
        removals.extend(super::knowledge::reveal_face_down(query, |owner| {
            departed.contains(&owner)
        })?);
        removals.extend(dungeon::clear_visits(state, game, departed));
        requests.extend(super::variant_deck::replaces_departed_plane(
            query,
            |owner| departed.contains(&owner),
        ));
    }
    removals.extend(super::speed::retirement_events(state, &mut requests)?);
    if requests.is_empty() {
        return Ok(removals);
    }
    let batch = propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: rules,
        },
        &requests,
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    let lingering = super::lingering_static::events(state, pack.catalog(), &batch)?;
    removals.push(MagicEventKind::ZoneChanged(batch));
    removals.extend(lingering);
    Ok(removals)
}

fn control_effects(
    state: &MagicState,
    rules: &CharacteristicRules,
    game: GameInstanceId,
    departed: &BTreeSet<PlayerId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut removals = Vec::new();
    for (id, effect) in state
        .effects()
        .iter()
        .filter(|(_, effect)| effect.game == game)
    {
        if departed
            .iter()
            .any(|player| super::controlled_play::gives_player_control(effect, *player))
        {
            removals.push(MagicEventKind::EffectRemoved {
                effect: id,
                before: Box::new(effect.clone()),
            });
        } else if let EffectKind::Continuous(continuous) = &effect.kind {
            removals.extend(control_parts_ended(
                id, effect, continuous, rules, departed,
            )?);
        }
    }
    Ok(removals)
}

/// The change of a continuous effect whose parts give a player of `departed`
/// control. Only those parts end: the other parts of the same effect, such as
/// haste, last as long as they would (rule 800.4a). One pass of the parts.
fn control_parts_ended(
    id: EffectId,
    effect: &EffectState,
    continuous: &ContinuousEffect,
    rules: &CharacteristicRules,
    departed: &BTreeSet<PlayerId>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let mut kept = Vec::with_capacity(continuous.parts.len());
    for (index, part) in continuous.parts.iter().enumerate() {
        let gives = rules
            .control_recipient(
                part.operation,
                part.captures(&effect.captured)
                    .ok_or(EngineFault::Characteristics)?,
            )
            .map_err(|_| EngineFault::Characteristics)?
            .is_some_and(|player| departed.contains(&player));
        if !gives {
            kept.push((index, part.clone()));
        }
    }
    if kept.len() == continuous.parts.len() {
        return Ok(None);
    }
    let before = Box::new(effect.clone());
    if kept.is_empty() {
        return Ok(Some(MagicEventKind::EffectRemoved { effect: id, before }));
    }
    let affected = match &continuous.affected {
        AffectedSetPolicy::PerPart(sets) => {
            let mut renumbered = Vec::with_capacity(sets.len());
            for (position, (index, _)) in kept.iter().enumerate() {
                let position = u16::try_from(position).map_err(|_| EngineFault::Characteristics)?;
                renumbered.extend(
                    sets.iter()
                        .filter(|set| usize::from(set.part) == *index)
                        .map(|set| PartAffectedSet {
                            part: position,
                            objects: set.objects.clone(),
                        }),
                );
            }
            AffectedSetPolicy::PerPart(renumbered)
        }
        AffectedSetPolicy::Dynamic(_)
        | AffectedSetPolicy::Locked(_)
        | AffectedSetPolicy::LockedSpellToPermanent(_) => continuous.affected.clone(),
    };
    let mut kept: Vec<_> = kept.into_iter().map(|(_, part)| part).collect();
    let mut after = effect.clone();
    after.captured = captures_of(&affected, &mut kept, &effect.captured)?;
    after.kind = EffectKind::Continuous(ContinuousEffect {
        affected,
        duration_conditions: continuous.duration_conditions.clone(),
        parts: kept,
    });
    Ok(Some(MagicEventKind::EffectChanged {
        effect: id,
        before,
        after: Box::new(after),
    }))
}

/// The captured values that `parts` read or that lock the affected set, with
/// the range of each part moved to the values that stay. An effect holds no
/// value of a part that ended. One pass of the parts and the values.
fn captures_of(
    affected: &AffectedSetPolicy,
    parts: &mut [LayerPart],
    captured: &[TypedValue],
) -> Result<Vec<TypedValue>, EngineFault> {
    let locked: BTreeSet<&ObjectReference> = match affected {
        AffectedSetPolicy::Locked(objects) => objects.iter().collect(),
        AffectedSetPolicy::Dynamic(_)
        | AffectedSetPolicy::LockedSpellToPermanent(_)
        | AffectedSetPolicy::PerPart(_) => BTreeSet::new(),
    };
    let mut read = vec![false; captured.len()];
    for part in parts.iter() {
        read.get_mut(usize::from(part.capture_range.start)..usize::from(part.capture_range.end))
            .ok_or(EngineFault::Characteristics)?
            .fill(true);
    }
    let mut values = Vec::with_capacity(captured.len());
    // For each old position, the number of values that stay before it.
    let mut moved = Vec::with_capacity(captured.len() + 1);
    for (value, read) in captured.iter().zip(read) {
        moved.push(u16::try_from(values.len()).map_err(|_| EngineFault::Characteristics)?);
        if read || matches!(value, TypedValue::Object(object) if locked.contains(object)) {
            values.push(value.clone());
        }
    }
    moved.push(u16::try_from(values.len()).map_err(|_| EngineFault::Characteristics)?);
    for part in parts {
        let range = &mut part.capture_range;
        *range = moved[usize::from(range.start)]..moved[usize::from(range.end)];
    }
    Ok(values)
}

pub(crate) fn priority_recipient(
    state: &MagicState,
    game: GameInstanceId,
    player: PlayerId,
) -> Option<PlayerId> {
    let instance = state.instances.get(game)?;
    let start = instance
        .player_ring
        .iter()
        .position(|candidate| *candidate == player)?;
    instance
        .player_ring
        .iter()
        .cycle()
        .skip(start)
        .take(instance.player_ring.len())
        .copied()
        .find(|player| player_is_playing(state, game, *player))
}

/// The turn state after the players of `departed` left, if it changes: an
/// active player is marked as departed, and each effect of control by or over
/// such a player ends (CR 800.4a).
fn turn_without(
    turn: &crate::state::TurnMachineState,
    departed: &BTreeSet<PlayerId>,
) -> Option<crate::state::TurnMachineState> {
    let mut after = turn.clone();
    if let TurnPlayer::Active(player) = turn.player
        && departed.contains(&player)
    {
        after.player = TurnPlayer::Departed(player);
    }
    if let Some(schedule) = after.schedule.as_deref_mut() {
        schedule.controls.retain(|control| {
            !departed.contains(&control.controller) && !departed.contains(&control.controlled)
        });
        schedule
            .turns_after_next
            .retain(|grant| !departed.contains(&grant.player));
        after.normalize_schedule();
    }
    (after != *turn).then_some(after)
}

fn priority_and_triggers(
    state: &MagicState,
    game: GameInstanceId,
    departed: &BTreeSet<PlayerId>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let instance = state
        .instances
        .get(game)
        .ok_or(EngineFault::DecisionRouting)?;
    let recipient = |player| priority_recipient(state, game, player);
    let conceded = departed.iter().any(|player| {
        instance.players.get(player).is_some_and(|state| {
            matches!(state.participation, PlayerParticipation::Conceded { .. })
        })
    });
    let mut events = Vec::new();
    for (flow, value) in instance.flows.iter() {
        if let Some(after) = turn_without(&value.turn, departed) {
            events.push(MagicEventKind::TurnChanged {
                game,
                flow,
                before: value.turn.clone(),
                after,
            });
        }
        let mut priority = value.priority.clone();
        // A departure during declaration cannot leave an input owned by the
        // absent attacker. No attackers were declared; survivors still receive
        // this step's priority before skipping blockers and damage (CR 508.8).
        if value.turn.step == Some(StepKind::DeclareAttackers)
            && departed.contains(&value.turn.player.id())
            && value
                .combat
                .as_ref()
                .is_some_and(|combat| combat.stage == CombatStage::Beginning)
        {
            events.push(MagicEventKind::CombatChanged {
                game,
                flow,
                before: value.combat.clone().map(Box::new),
                after: None,
            });
            priority = if let Some(holder) = recipient(value.turn.player.id()) {
                PriorityState::Window {
                    holder,
                    started_with: holder,
                    passed: Vec::new(),
                    revision: StateRevision(
                        state
                            .revision
                            .0
                            .checked_add(1)
                            .ok_or(EngineFault::RevisionOverflow)?,
                    ),
                }
            } else {
                PriorityState::Unavailable
            };
        }
        let next_priority = match &priority {
            PriorityState::Window {
                holder,
                started_with,
                passed,
                revision,
            } => {
                if let (Some(next_holder), Some(next_started)) = (
                    recipient(*holder),
                    if conceded {
                        recipient(*holder)
                    } else {
                        recipient(*started_with)
                    },
                ) {
                    let mut next_passed = if conceded {
                        Vec::new()
                    } else {
                        passed
                            .iter()
                            .copied()
                            .filter(|player| !departed.contains(player))
                            .collect()
                    };
                    let mut next = PriorityState::Window {
                        holder: next_holder,
                        started_with: next_started,
                        passed: std::mem::take(&mut next_passed),
                        revision: *revision,
                    };
                    if next != value.priority
                        && let PriorityState::Window { revision, .. } = &mut next
                    {
                        *revision = StateRevision(
                            state
                                .revision
                                .0
                                .checked_add(1)
                                .ok_or(EngineFault::RevisionOverflow)?,
                        );
                    }
                    next
                } else {
                    // Every remaining player departed simultaneously (draw).
                    PriorityState::Unavailable
                }
            }
            PriorityState::TriggerPlacement { holder } => recipient(*holder)
                .map_or(PriorityState::Unavailable, |holder| {
                    PriorityState::TriggerPlacement { holder }
                }),
            PriorityState::Unavailable => PriorityState::Unavailable,
        };
        if next_priority != value.priority {
            events.push(MagicEventKind::PriorityChanged {
                game,
                flow,
                before: value.priority.clone(),
                after: next_priority,
            });
        }
        let mut pending = value.pending_triggers.clone();
        pending.retain(|trigger| !departed.contains(&trigger.controller));
        if pending != value.pending_triggers {
            events.push(MagicEventKind::PendingTriggersChanged {
                game,
                flow,
                before: value.pending_triggers.clone(),
                after: pending,
            });
        }
    }
    Ok(events)
}
