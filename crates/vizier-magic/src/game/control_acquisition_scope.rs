//! Select the exact cheap candidates unless a control contribution can apply.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use crate::state::{
    CharacteristicEffectOperation, CharacteristicRules, CommittedEvent, EffectKind, EffectState,
    MagicEventKind, MagicState, ObjectRole, StaticContributionSourceScope,
};
use crate::{CardPack, EngineFault};

use super::{Snapshot, derived_controllers, observations};
use crate::state::{GameInstanceId, HistoryObservation};

#[derive(Debug, PartialEq, Eq)]
pub(in crate::game) enum Before {
    Explicit(Snapshot),
    BaseControllers {
        previous: Snapshot,
        explicit: Snapshot,
    },
    DerivedControllers(Snapshot),
}

impl Before {
    /// An explicit record with no earlier controller holds only new objects.
    pub(in crate::game) fn may_move_control(&self) -> bool {
        match self {
            Self::Explicit(explicit) => explicit.values().any(Option::is_some),
            Self::BaseControllers { .. } | Self::DerivedControllers(_) => true,
        }
    }
}

pub(in crate::game) fn before(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &CommittedEvent,
) -> Result<Option<Before>, EngineFault> {
    if !super::enabled(pack, event) {
        return Ok(None);
    }
    snapshot(state, pack, rules, &event.kind)
}

pub(in crate::game) fn snapshot(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    kind: &MagicEventKind,
) -> Result<Option<Before>, EngineFault> {
    if !state.control_dependent_boundary(kind) {
        return Ok(None);
    }
    if has_control_modifiers(state, pack, rules)? {
        return derived_controllers(state, pack, rules)
            .map(Before::DerivedControllers)
            .map(Some);
    }
    without_modifiers(state, pack, rules, kind)
}

/// Skip the retained operation and grant indexes on an effect-free board.
/// A catalog with possible control sources only needs its live source index.
/// Even when no source is present, an event may introduce one directly.
pub(in crate::game) fn select(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    kind: &MagicEventKind,
) -> Result<Option<Before>, EngineFault> {
    if state.instances.len() == 1
        && state.has_static_free_battlefield(state.active_game_id(), pack.catalog(), rules)
    {
        if !state.control_dependent_boundary(kind) {
            return Ok(None);
        }
        return without_modifiers(state, pack, rules, kind);
    }
    if !state.effects().is_empty() {
        return snapshot(state, pack, rules, kind);
    }
    if pack.has_static_control_sources() {
        if !state.control_dependent_boundary(kind) {
            return Ok(None);
        }
        for (game, _) in state.instances.iter() {
            if state.active_or_enclosing_flow(game).is_some()
                && state
                    .has_printed_control_source(game, pack.catalog(), rules)
                    .map_err(|_| EngineFault::Characteristics)?
            {
                return derived_controllers(state, pack, rules)
                    .map(Before::DerivedControllers)
                    .map(Some);
            }
        }
    }
    without_modifiers(state, pack, rules, kind)
}

fn without_modifiers(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    kind: &MagicEventKind,
) -> Result<Option<Before>, EngineFault> {
    let (explicit, may_introduce_control) = explicit_changes(kind, pack, rules)?;
    if may_introduce_control {
        return Ok(Some(Before::BaseControllers {
            previous: state
                .objects()
                .iter()
                .filter_map(|(id, object)| {
                    let ObjectRole::Permanent(permanent) = &object.role else {
                        return None;
                    };
                    Some((id, Some(permanent.base_controller)))
                })
                .collect(),
            explicit,
        }));
    }
    Ok((!explicit.is_empty()).then_some(Before::Explicit(explicit)))
}

pub(in crate::game) fn after(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    before: &Before,
) -> Result<BTreeMap<GameInstanceId, Vec<HistoryObservation>>, EngineFault> {
    let (previous, current) = controllers(state, pack, rules, before)?;
    Ok(observations(state, previous, &current))
}

pub(in crate::game) fn controllers<'a>(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    before: &'a Before,
) -> Result<(&'a Snapshot, Snapshot), EngineFault> {
    let explicit = match before {
        Before::Explicit(explicit) => explicit,
        Before::BaseControllers { previous, explicit } => {
            if has_control_modifiers(state, pack, rules)? {
                return Ok((previous, derived_controllers(state, pack, rules)?));
            }
            explicit
        }
        Before::DerivedControllers(previous) => {
            return Ok((previous, derived_controllers(state, pack, rules)?));
        }
    };
    let current = explicit
        .keys()
        .filter_map(|id| {
            let ObjectRole::Permanent(permanent) = &state.objects().get(*id)?.role else {
                return None;
            };
            Some((*id, Some(permanent.base_controller)))
        })
        .collect();
    Ok((explicit, current))
}

fn has_control_modifiers(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<bool, EngineFault> {
    for (game, _) in state.instances.iter() {
        if state.active_or_enclosing_flow(game).is_some()
            && (state
                .has_continuous_operation(game, rules, control_or_grant)
                .map_err(|_| EngineFault::Characteristics)?
                || state
                    .has_static_contribution_sources(
                        game,
                        pack.catalog(),
                        rules,
                        StaticContributionSourceScope::Control,
                    )
                    .map_err(|_| EngineFault::Characteristics)?)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn control_or_grant(operation: CharacteristicEffectOperation) -> bool {
    matches!(
        operation,
        CharacteristicEffectOperation::SetController { .. }
            | CharacteristicEffectOperation::GrantAbility { .. }
            | CharacteristicEffectOperation::GrantAbilityWithSpending { .. }
            | CharacteristicEffectOperation::GrantAbilityInstance { .. }
    )
}

pub(in crate::game) fn introduces_control_effect(
    effect: &EffectState,
    rules: &CharacteristicRules,
) -> bool {
    let EffectKind::Continuous(continuous) = &effect.kind else {
        return false;
    };
    continuous.parts.iter().any(|part| {
        rules
            .effect_operation(part.operation)
            .is_some_and(control_or_grant)
    })
}

fn explicit_changes(
    event: &MagicEventKind,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<(Snapshot, bool), EngineFault> {
    let printed = |object: &crate::state::ObjectState| {
        MagicState::copiable_control_source(pack.catalog(), rules, object)
            .map_err(|_| EngineFault::Characteristics)
    };
    let mut explicit = Snapshot::new();
    let may_introduce_control = match event {
        MagicEventKind::ObjectCreated { object, .. } => {
            if matches!(object.role, ObjectRole::Permanent(_)) {
                explicit.insert(object.id, None);
            }
            printed(object)?
        }
        MagicEventKind::ZoneChanged(batch) | MagicEventKind::CardsDrawn { cards: batch, .. } => {
            let mut new_control_source = false;
            for successor in batch.transitions.iter().flat_map(|move_| &move_.successors) {
                if matches!(successor.object.role, ObjectRole::Permanent(_)) {
                    explicit.insert(successor.object.id, None);
                    new_control_source |= printed(&successor.object)?;
                }
            }
            new_control_source
        }
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by: _,
        } => {
            if before.base_controller != after.base_controller {
                explicit.insert(*object, Some(before.base_controller));
            }
            false
        }
        MagicEventKind::EffectCreated(effect) => introduces_control_effect(effect, rules),
        MagicEventKind::EffectChanged { after, .. } => introduces_control_effect(after, rules),
        MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::GameInstanceCreated(_) => true,
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::DamageDealt(_)
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. } => false,
    };
    Ok((explicit, may_introduce_control))
}
