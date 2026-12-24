//! Editable initial damage allocations, produced and checked by the rules owner.
use crate::{
    CombatDamageChoice, CombatDamageTarget, MagicEngine, ViewerProjection, VisibleDamageDefault,
    VisibleTarget,
};
use std::{cmp::Reverse, collections::BTreeMap};
use vizier_core::ObjectId;

impl MagicEngine {
    pub(in crate::game) fn suggested_combat_damage(
        &self,
        combat: &crate::state::CombatState,
        source: ObjectId,
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleDamageDefault> {
        let Some(choices) = self.default_damage_choices(combat, source) else {
            return Vec::new();
        };
        if self
            .validate_combat_damage_choices(combat, &[source], &choices)
            .is_err()
        {
            return Vec::new();
        }
        choices
            .into_iter()
            .map(|choice| VisibleDamageDefault {
                amount: choice.amount,
                recipient: match choice.recipient {
                    CombatDamageTarget::Object(object) => {
                        VisibleTarget::Handle(projection.handle(object))
                    }
                    CombatDamageTarget::Player(player) => VisibleTarget::Player(player),
                },
            })
            .collect()
    }

    fn default_damage_choices(
        &self,
        combat: &crate::state::CombatState,
        source: ObjectId,
    ) -> Option<Vec<CombatDamageChoice>> {
        if let Some(defender) = self.as_unblocked_defender(combat, source) {
            return Some(vec![CombatDamageChoice {
                source,
                recipient: match defender {
                    crate::state::DefenderRef::Player(player) => CombatDamageTarget::Player(player),
                    crate::state::DefenderRef::Planeswalker(
                        crate::state::ObjectReference::Live(object),
                    )
                    | crate::state::DefenderRef::Battle(crate::state::ObjectReference::Live(
                        object,
                    )) => CombatDamageTarget::Object(object),
                    crate::state::DefenderRef::Planeswalker(
                        crate::state::ObjectReference::LastKnown(_),
                    )
                    | crate::state::DefenderRef::Battle(
                        crate::state::ObjectReference::LastKnown(_),
                    ) => return None,
                },
                amount: self.power(source)?.get().max(0),
            }]);
        }
        let (mut objects, players) = self.combat_damage_recipients(combat, source).ok()?;
        // Excess damage can go past the blockers to the permanent attacked.
        let permanent = self.trampled_permanent(combat, source);
        objects.retain(|object| Some(*object) != permanent);
        let mut remaining = self.power(source)?.get().max(0);
        let mut targets = objects
            .iter()
            .map(|object| {
                let characteristics = self.current_characteristics_shared(*object).ok()?;
                Some((
                    *object,
                    self.lethal_damage_from(source, *object).ok()?.get(),
                    self.object_has_keyword(*object, "Indestructible"),
                    characteristics
                        .power
                        .map_or(0, vizier_core::CheckedI64::get),
                    characteristics
                        .toughness
                        .map_or(0, vizier_core::CheckedI64::get),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        targets.sort_by_key(|(object, _, indestructible, power, toughness)| {
            (
                *indestructible,
                Reverse(*power),
                Reverse(*toughness),
                *object,
            )
        });
        let redirected = players.is_empty()
            && combat.attackers.iter().any(|attacker| {
                attacker.attacker == source
                    && attacker.block_status == crate::state::BlockStatus::Unblocked
            });
        if redirected {
            let target = targets
                .iter()
                .find(|(_, lethal, indestructible, _, _)| !indestructible && *lethal <= remaining)
                .or_else(|| targets.first())?;
            return Some(vec![CombatDamageChoice {
                source,
                recipient: CombatDamageTarget::Object(target.0),
                amount: remaining,
            }]);
        }
        let mut amounts = BTreeMap::new();
        for (object, lethal, indestructible, _, _) in &targets {
            let amount = if !indestructible && *lethal <= remaining {
                *lethal
            } else {
                0
            };
            amounts.insert(*object, amount);
            remaining -= amount;
        }
        // Trample requires lethal assignment even to an indestructible blocker.
        if !players.is_empty() || permanent.is_some() {
            for (object, lethal, _, _, _) in &targets {
                let extra = lethal.saturating_sub(amounts[object]).min(remaining);
                *amounts.get_mut(object)? += extra;
                remaining -= extra;
            }
        }
        let mut choices = Vec::new();
        if let Some(player) = players.first() {
            choices.push(CombatDamageChoice {
                source,
                recipient: CombatDamageTarget::Player(*player),
                amount: remaining,
            });
        } else if let Some(permanent) = permanent {
            choices.push(CombatDamageChoice {
                source,
                recipient: CombatDamageTarget::Object(permanent),
                amount: remaining,
            });
        } else if remaining > 0 {
            let object = targets.first()?.0;
            *amounts.get_mut(&object)? += remaining;
        }
        choices.extend(objects.into_iter().map(|object| CombatDamageChoice {
            source,
            recipient: CombatDamageTarget::Object(object),
            amount: amounts[&object],
        }));
        Some(choices)
    }
}
