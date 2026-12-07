//! Persist actual control transitions caused by dynamic layer-two effects.
//! The effect's ordering timestamp does not change when its recipient changes.
use super::EngineFault;
use crate::{
    CardPack,
    state::{
        CharacteristicRules, MagicEventKind, MagicState, ObjectRole, Timestamp,
        derive_controller_since,
    },
};
use vizier_core::ObjectId;

#[path = "control_acquisition.rs"]
pub(crate) mod acquisition;

pub(super) fn snapshot(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    event: &MagicEventKind,
) -> Result<Option<acquisition::scope::Before>, EngineFault> {
    // Creating a control effect supplies its own layer timestamp. Writing an
    // extra permanent snapshot there would invalidate a retained continuation.
    if matches!(event, MagicEventKind::EffectCreated(_)) {
        return Ok(None);
    }
    acquisition::scope::snapshot(state, pack, rules, event)
}

pub(super) fn changes(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    before: Option<acquisition::scope::Before>,
    timestamp: Timestamp,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let Some(before) = before else {
        return Ok(Vec::new());
    };
    let (previous, current) = acquisition::scope::controllers(state, pack, rules, before)?;
    let mut changes = Vec::new();
    for (object, prior_controller) in previous {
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
pub(super) type Pending = std::collections::BTreeMap<ObjectId, Timestamp>;

pub(super) fn defer(pending: &mut Pending, changes: Vec<MagicEventKind>) {
    for change in changes {
        let MagicEventKind::PermanentChanged { object, after, .. } = change else {
            unreachable!("control transition writer");
        };
        pending.insert(object, after.controlled_since);
    }
}

pub(super) fn finish(state: &MagicState, pending: Pending) -> Vec<MagicEventKind> {
    pending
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
        .collect()
}
