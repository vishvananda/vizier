//! Activations of a mana ability whose mana can be of any combination of
//! colors. Each combination is one activation of the ability (rule 605.3b).

use vizier_content_magic::{AbilityDefinition, mana_combination};
use vizier_core::{ObjectId, PlayerId};

use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaCombination, ManaKind, ManaPick};

/// The most combinations of mixed colors that one ability offers. An ability
/// that adds more mana than this bound allows offers one color at a time.
const MOST_OFFERED: usize = 128;

impl MagicEngine {
    /// The picks of an ability: each of `kinds` alone, and for an ability
    /// whose mana can be divided, each mixed combination of its amount.
    pub(super) fn mana_picks(
        &self,
        player: PlayerId,
        object: ObjectId,
        ordinal: u32,
        ability: &AbilityDefinition,
        kinds: &[ManaKind],
    ) -> Vec<ManaPick> {
        let mut picks = kinds
            .iter()
            .copied()
            .map(ManaPick::Kind)
            .collect::<Vec<_>>();
        if kinds.len() < 2 || !self.divides_mana(ability) {
            return picks;
        }
        if ability.activation_time_source_counter_payment().is_some() {
            picks.extend(self.counted_divisions(object, ordinal, kinds));
        } else if let Some(amount) = self.combination_amount(player, object, ordinal, kinds[0]) {
            picks.extend(mixed(kinds, amount).into_iter().map(ManaPick::Combination));
        }
        picks
    }

    /// Whether `pick` is mana that this ability can add. The ability offers
    /// its divisions only up to a bound, but a player names one division with
    /// the activation, and that one is checked by itself (rule 106.4).
    pub(super) fn mana_pick_offered(
        &self,
        player: PlayerId,
        object: ObjectId,
        ordinal: u32,
        offered: &[ManaPick],
        pick: ManaPick,
    ) -> bool {
        offered.contains(&pick)
            || self
                .unlisted_division(player, object, ordinal, pick)
                .is_some_and(|kind| offered.contains(&ManaPick::Kind(kind)))
    }

    /// Whether `selected` is one of the `listed` activations, or a division
    /// of the mana of one that is not listed.
    pub(super) fn mana_activation_listed(
        &self,
        player: PlayerId,
        listed: &[ManaAbilityActivation],
        selected: ManaAbilityActivation,
    ) -> bool {
        listed.contains(&selected)
            || selected.mana_kind.is_some_and(|pick| {
                self.unlisted_division(player, selected.source, selected.ability_ordinal, pick)
                    .is_some_and(|kind| {
                        listed.contains(&ManaAbilityActivation {
                            mana_kind: Some(ManaPick::Kind(kind)),
                            ..selected
                        })
                    })
            })
    }

    /// For a division among colors that the ability can make of its mana, one
    /// of its colors. The work does not grow with the number of divisions.
    pub(super) fn unlisted_division(
        &self,
        player: PlayerId,
        object: ObjectId,
        ordinal: u32,
        pick: ManaPick,
    ) -> Option<ManaKind> {
        let ManaPick::Combination(combination) = pick else {
            return None;
        };
        let ability = self.effective_mana_ability_definition(object, ordinal)?;
        if ability.activation.as_ref()?.taps_source
            && !self
                .land_tap_mana_replacements(object)
                .ok()?
                .kinds
                .is_empty()
        {
            return None;
        }
        let kinds = self.intrinsic_mana_kinds(player, object, ability).ok()?;
        let first = combination.parts().next()?.0;
        if !self.divides_mana(ability)
            || combination.parts().any(|(kind, _)| !kinds.contains(&kind))
        {
            return None;
        }
        let fits = if ability.activation_time_source_counter_payment().is_some() {
            let held = self.mana_counters_available(ManaAbilityActivation {
                source: object,
                ability_ordinal: ordinal,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            })?;
            combination.total() <= held
        } else if self.mana_announced_variable(ability).is_some() {
            // The division states X, and the payment of X is checked.
            true
        } else {
            self.combination_amount(player, object, ordinal, first) == Some(combination.total())
        };
        fits.then_some(first)
    }

    /// The divisions of each number of counters that the source holds, the
    /// smallest first, within the bound of the offered divisions.
    fn counted_divisions(
        &self,
        object: ObjectId,
        ordinal: u32,
        kinds: &[ManaKind],
    ) -> Vec<ManaPick> {
        let held = self.mana_counters_available(ManaAbilityActivation {
            source: object,
            ability_ordinal: ordinal,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        });
        let mut found = Vec::new();
        for amount in 2..=held.unwrap_or(0).min(ManaCombination::MOST) {
            let next = mixed(kinds, amount);
            if next.is_empty() || found.len() + next.len() > MOST_OFFERED {
                break;
            }
            found.extend(next.into_iter().map(ManaPick::Combination));
        }
        found
    }

    fn divides_mana(&self, ability: &AbilityDefinition) -> bool {
        ability
            .programs
            .resolution
            .and_then(|id| self.pack.catalog().program(id))
            .is_some_and(mana_combination)
    }

    /// The mana that the program adds, before anything replaces it.
    fn combination_amount(
        &self,
        player: PlayerId,
        object: ObjectId,
        ordinal: u32,
        kind: ManaKind,
    ) -> Option<u32> {
        let effects = self
            .mana_effects_for(
                player,
                ManaAbilityActivation {
                    source: object,
                    ability_ordinal: ordinal,
                    mana_kind: Some(kind.into()),
                    sacrifice: None,
                    counters_removed: None,
                },
                None,
            )
            .ok()??;
        effects.iter().find_map(|effect| match effect {
            ProgramEffect::CoreAction(CoreActionEffect::AddResource { amount, .. }) => {
                Some(*amount)
            }
            _ => None,
        })
    }
}

/// Divides the one resource addition of `effects` among the colors of the
/// combination. Another amount gives no mana: the offer was for the amount of
/// the program.
pub(super) fn divide(
    mut effects: Vec<ProgramEffect>,
    combination: ManaCombination,
) -> Vec<ProgramEffect> {
    let Some((index, player, expires)) =
        effects
            .iter()
            .enumerate()
            .find_map(|(index, effect)| match effect {
                ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                    player,
                    amount,
                    expires,
                    ..
                }) if *amount == combination.total() => Some((index, *player, *expires)),
                _ => None,
            })
    else {
        return Vec::new();
    };
    effects.splice(
        index..=index,
        combination.parts().map(|(kind, amount)| {
            ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                player,
                kind,
                amount,
                expires,
            })
        }),
    );
    effects
}

/// Each way to divide `amount` among `kinds` that uses two kinds or more. The
/// result is empty when there are more ways than an ability offers.
fn mixed(kinds: &[ManaKind], amount: u32) -> Vec<ManaCombination> {
    let order = [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
    ];
    let slots = (0..order.len())
        .filter(|slot| kinds.contains(&order[*slot]))
        .collect::<Vec<_>>();
    if !(2..=ManaCombination::MOST).contains(&amount) || slots.len() < 2 {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut counts = [0_u32; 5];
    if spread(&slots, amount, &mut counts, &mut found) {
        found
    } else {
        Vec::new()
    }
}

/// Puts `left` mana on `slots`. It returns false when the bound is passed.
fn spread(
    slots: &[usize],
    left: u32,
    counts: &mut [u32; 5],
    found: &mut Vec<ManaCombination>,
) -> bool {
    let Some((first, rest)) = slots.split_first() else {
        return true;
    };
    if rest.is_empty() {
        counts[*first] = left;
        if let Some(combination) = ManaCombination::new(*counts) {
            if found.len() == MOST_OFFERED {
                return false;
            }
            found.push(combination);
        }
        counts[*first] = 0;
        return true;
    }
    for count in (0..=left).rev() {
        counts[*first] = count;
        if !spread(rest, left - count, counts, found) {
            return false;
        }
    }
    counts[*first] = 0;
    true
}

#[cfg(test)]
mod tests {
    use super::{MOST_OFFERED, mixed};
    use crate::state::ManaKind;

    #[test]
    fn mixed_combinations_are_bounded() {
        let all = [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ];
        // C(8, 4) divisions of four mana, less the five of one color.
        assert_eq!(mixed(&all, 4).len(), 65);
        assert_eq!(mixed(&all, 5).len(), 121);
        assert!(mixed(&all, 6).is_empty());
        assert_eq!(mixed(&all[..2], 3).len(), 2);
        assert!(mixed(&all[..2], 1).is_empty());
        assert!(all.len() < MOST_OFFERED);
    }
}
