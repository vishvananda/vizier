//! Stable occurrence identifiers for one controller-chosen target group per opponent.
//! Ordinary target-spec IDs occupy the bounded u16 catalog range. Expanded
//! occurrences retain their player's identity so concession cannot rebind them.
use crate::{TargetChooser, TargetGroupDefinition, TargetPredicate};
use vizier_core::PlayerId;

const PLAYER_GROUP_BASE: u32 = u16::MAX as u32 + 1;

#[must_use]
pub fn player_group(player: PlayerId) -> Option<u32> {
    PLAYER_GROUP_BASE.checked_add(player.0)
}

#[must_use]
pub fn group_player(id: u32) -> Option<PlayerId> {
    id.checked_sub(PLAYER_GROUP_BASE).map(PlayerId)
}

#[must_use]
pub fn definition(groups: &[TargetGroupDefinition], id: u32) -> Option<&TargetGroupDefinition> {
    if group_player(id).is_some() {
        let [group] = groups else {
            return None;
        };
        (group.chooser == TargetChooser::AbilityControllerForEachOpponent).then_some(group)
    } else {
        groups.get(usize::try_from(id.checked_sub(1)?).ok()?)
    }
}

/// Expanded occurrences require a single optional object group; modal/mixed
/// groups have no stable occurrence layout in this contract.
pub(crate) fn valid(ability: &crate::AbilityDefinition) -> bool {
    if ability.mode_choice.as_ref().is_some_and(|choice| {
        choice.modes.iter().any(|mode| {
            mode.targets
                .iter()
                .any(|group| group.chooser == TargetChooser::AbilityControllerForEachOpponent)
        })
    }) {
        return false;
    }
    if !ability
        .targets
        .iter()
        .any(|group| group.chooser == TargetChooser::AbilityControllerForEachOpponent)
    {
        return true;
    }
    let [group] = ability.targets.as_slice() else {
        return false;
    };
    ability.mode_choice.is_none()
        && ability.kind != crate::AbilityKind::Static
        && group.minimum == 0
        && group.maximum == 1
        && group.distinct
        && group.maximum_source_counter.is_none()
        && supports_permanent_predicate(&group.predicate)
}

fn supports_permanent_predicate(predicate: &TargetPredicate) -> bool {
    match predicate {
        TargetPredicate::PermanentTypes(types) => !types.is_empty(),
        TargetPredicate::Permanent
        | TargetPredicate::PermanentCharacteristics { .. }
        | TargetPredicate::PermanentSubtypes(_)
        | TargetPredicate::PermanentTypesOrSubtypes { .. }
        | TargetPredicate::SnowLand
        | TargetPredicate::CreatureOrPlaneswalker
        | TargetPredicate::TappedCreature => true,
        _ => false,
    }
}
