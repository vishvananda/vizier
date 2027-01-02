//! Persist actual control transitions caused by dynamic layer-two effects.
//! The effect's ordering timestamp does not change when its recipient changes.
use super::EngineFault;
use crate::{
    CardPack,
    state::{
        CharacteristicRules, EffectId, MagicEventKind, MagicState, ObjectRole, Timestamp,
        derive_controller_since,
    },
};
use vizier_core::ObjectId;

#[path = "control_acquisition.rs"]
pub(crate) mod acquisition;

/// The two consumers share their pre-event read. Acquisition observes
/// immediately after staging. Continuity observes again after any history
/// markers, because their event cursors can expire rules inputs.
pub(super) struct Observation {
    before: acquisition::scope::Before,
    acquisition: bool,
    continuity: bool,
}

impl Observation {
    pub(super) fn history(&self) -> Option<&acquisition::scope::Before> {
        self.acquisition.then_some(&self.before)
    }

    pub(super) fn continuity(&self) -> Option<&acquisition::scope::Before> {
        self.continuity.then_some(&self.before)
    }
}

/// Whether a permanent that is on the battlefield can have another controller
/// after this event. The selection of control history answers it, except for
/// a new effect, which has its own timestamp and is no part of that history.
pub(super) fn may_move_control(
    observation: Option<&Observation>,
    rules: &CharacteristicRules,
    kind: &MagicEventKind,
) -> bool {
    if let MagicEventKind::EffectCreated(effect) = kind {
        return acquisition::scope::introduces_control_effect(effect, rules);
    }
    observation.is_some_and(|observation| observation.before.may_move_control())
}

pub(super) fn snapshot(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &crate::state::CommittedEvent,
    checked: bool,
) -> Result<Option<Observation>, EngineFault> {
    let acquisition = acquisition::enabled(pack, event);
    // Creating an effect already supplies its own layer timestamp.
    let continuity = !matches!(event.kind, MagicEventKind::EffectCreated(_));
    if !continuity && !acquisition {
        return Ok(None);
    }
    let before = acquisition::scope::select(state, pack, rules, &event.kind)?;
    if checked {
        check_snapshot(state, pack, rules, event, before.as_ref())?;
    }
    Ok(before.map(|before| Observation {
        before,
        acquisition,
        continuity,
    }))
}

#[cold]
fn check_snapshot(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &crate::state::CommittedEvent,
    selected: Option<&acquisition::scope::Before>,
) -> Result<(), EngineFault> {
    if !matches!(event.kind, MagicEventKind::EffectCreated(_)) {
        let reference = acquisition::scope::snapshot(state, pack, rules, &event.kind)?;
        assert_eq!(selected, reference.as_ref(), "control continuity snapshot");
    }
    let history = acquisition::scope::before(state, pack, rules, event)?;
    assert_eq!(
        selected.filter(|_| acquisition::enabled(pack, event)),
        history.as_ref(),
        "control history snapshot"
    );
    Ok(())
}

pub(super) fn changes(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    before: &acquisition::scope::Before,
    timestamp: Timestamp,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (previous, current) = acquisition::scope::controllers(state, pack, rules, before)?;
    let mut changes = Vec::new();
    for (&object, &prior_controller) in previous {
        if prior_controller.is_none() || current.get(&object) == Some(&prior_controller) {
            continue;
        }
        let Some(object_state) = state.objects().get(object) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object_state.role else {
            continue;
        };
        let (_, since) = derive_controller_since(state, pack.catalog(), rules, object)
            .map_err(|_| EngineFault::Characteristics)?;
        if since.is_some_and(|since| since >= timestamp) {
            continue;
        }
        let mut after = permanent.clone();
        after.controlled_since = timestamp;
        changes.push(MagicEventKind::PermanentChanged {
            object,
            before: permanent.clone(),
            after,
            tapped_by: None,
        });
    }
    Ok(changes)
}

/// Keep the last transition even when control returns to its original player
/// within one planned group. A surviving object keeps its exact incarnation.
#[derive(Default)]
pub(super) struct Pending {
    transitions: std::collections::BTreeMap<ObjectId, Timestamp>,
    // Keep observation order for the reducer. Membership prevents a
    // one-shot watcher firing again before its effect is physically removed.
    retirements: Vec<EffectId>,
    retired: std::collections::HashSet<EffectId>,
}

impl Pending {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.transitions.is_empty() && self.retirements.is_empty()
    }

    /// Whether the watcher fired in this group and only its removal waits.
    pub(super) fn is_retired(&self, effect: EffectId) -> bool {
        self.retired.contains(&effect)
    }

    /// Keep the slot live until every effect with a reserved arena ID
    /// has been inserted. Stop observing immediately, including later
    /// events in the same prepared group.
    pub(super) fn retire(&mut self, effect: EffectId) -> bool {
        if !self.retired.insert(effect) {
            return false;
        }
        self.retirements.push(effect);
        true
    }
}

pub(super) fn defer(pending: &mut Pending, changes: Vec<MagicEventKind>) {
    for change in changes {
        let MagicEventKind::PermanentChanged { object, after, .. } = change else {
            unreachable!("control transition writer");
        };
        pending.transitions.insert(object, after.controlled_since);
    }
}

pub(super) fn finish(state: &MagicState, pending: Pending) -> Vec<MagicEventKind> {
    // A zone change in the group may have rewritten a watcher's source
    // or its captures to last-known references. Read the current before
    // image for this exact generation, skipping effects already removed.
    let retirements = pending.retirements.into_iter().filter_map(|effect| {
        Some(MagicEventKind::EffectRemoved {
            effect,
            before: Box::new(state.effects().get(effect)?.clone()),
        })
    });
    pending
        .transitions
        .into_iter()
        .filter_map(|(object, timestamp)| {
            let ObjectRole::Permanent(before) = &state.objects().get(object)?.role else {
                return None;
            };
            let mut after = before.clone();
            after.controlled_since = after.controlled_since.max(timestamp);
            (after != *before).then_some(MagicEventKind::PermanentChanged {
                object,
                before: before.clone(),
                after,
                tapped_by: None,
            })
        })
        .chain(retirements)
        .collect()
}
