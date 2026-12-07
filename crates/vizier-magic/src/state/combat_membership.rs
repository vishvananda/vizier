//! Combat removal shared by zone transitions, regeneration, and rule effects.

use super::{CombatDamageRecipient, DefenderRef, ObjectReference};
use std::collections::BTreeSet;
use vizier_core::ObjectId;

pub(crate) fn remove_from_combat(combat: &mut crate::state::CombatState, target: ObjectId) {
    combat
        .attackers
        .retain(|attacker| attacker.attacker != target);
    combat.blockers.retain(|blocker| blocker.blocker != target);
    for blocker in &mut combat.blockers {
        blocker.attackers.retain(|attacker| *attacker != target);
    }
    // CR 509.1g: removing the last attacker does not remove its blocker.
    // Empty attacker lists retain blocking status until combat ends, while
    // damage divisions below still lose references to the removed creature.
    let participants: BTreeSet<ObjectId> = combat
        .attackers
        .iter()
        .map(|attacker| attacker.attacker)
        .chain(combat.blockers.iter().map(|blocker| blocker.blocker))
        .collect();
    if let Some(damage) = &mut combat.damage_step {
        damage
            .first_step_non_strikers
            .retain(|object| participants.contains(object));
        damage
            .assignments
            .retain(|assignment| participants.contains(&assignment.source));
        for assignment in &mut damage.assignments {
            assignment.recipients.retain(|division| {
                !matches!(
                    division.recipient,
                    CombatDamageRecipient::Object(ObjectReference::Live(object))
                        | CombatDamageRecipient::Defender(DefenderRef::Planeswalker(ObjectReference::Live(object))
                            | DefenderRef::Battle(ObjectReference::Live(object)))
                        if object == target
                )
            });
        }
        damage
            .assignments
            .retain(|assignment| !assignment.recipients.is_empty());
    }
}
