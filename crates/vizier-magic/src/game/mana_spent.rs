//! Actual casting mana, including colorless, excluding free casts, copies, and nonmana contributions.
use super::query::RulesQuery;
use crate::state::{CastMethod, GameInt, ManaKind, ObjectReference, ObjectRole, PaymentRecord};
use vizier_content_magic::ManaColor;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CastingMana {
    amounts: [i64; 6],
    /// How much of those amounts a snow source produced (rule 107.4h).
    snow: i64,
}

impl CastingMana {
    /// The six kinds of mana, then the snow mana.
    pub(super) fn parts(self) -> [i64; 7] {
        let [white, blue, black, red, green, colorless] = self.amounts;
        [white, blue, black, red, green, colorless, self.snow]
    }
    pub(super) fn from_parts(parts: [i64; 7]) -> Self {
        let [white, blue, black, red, green, colorless, snow] = parts;
        Self {
            amounts: [white, blue, black, red, green, colorless],
            snow,
        }
    }
    pub(crate) const fn snow(&self) -> i64 {
        self.snow
    }
    pub(super) fn from_payment(payment: &PaymentRecord) -> Self {
        let mut amounts = [0_i64; 6];
        let mut snow = 0_i64;
        for paid in &payment.payments {
            let index = match paid.kind {
                ManaKind::White => 0,
                ManaKind::Blue => 1,
                ManaKind::Black => 2,
                ManaKind::Red => 3,
                ManaKind::Green => 4,
                ManaKind::Colorless => 5,
            };
            if paid.amount > GameInt::ZERO {
                // Threshold queries may saturate; no consumer spends this aggregate.
                amounts[index] = amounts[index].saturating_add(paid.amount.get());
                if paid.snow {
                    snow = snow.saturating_add(paid.amount.get());
                }
            }
        }
        Self { amounts, snow }
    }
    pub(super) fn from_role(role: &ObjectRole) -> Self {
        match role {
            ObjectRole::Spell(spell) if spell.cast_via != CastMethod::Copy => {
                Self::from_payment(&spell.payment)
            }
            _ => Self::default(),
        }
    }
    /// The mana spent to cast this spell or to activate this ability. A copy
    /// was neither cast nor activated (rule 707.10).
    pub(super) fn from_stack(role: &ObjectRole) -> Self {
        match role {
            ObjectRole::StackAbility(ability) if !ability.is_copy => {
                Self::from_payment(&ability.payment)
            }
            ObjectRole::StackAbility(_)
            | ObjectRole::Spell(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Permanent(_)
            | ObjectRole::ZoneCard
            | ObjectRole::Emblem { .. } => Self::from_role(role),
        }
    }
    /// Whether any mana was spent.
    pub(super) fn any(&self) -> bool {
        self.amounts.iter().any(|amount| *amount > 0)
    }
    pub(crate) fn colors(&self) -> i64 {
        i64::try_from(
            self.amounts[..5]
                .iter()
                .filter(|amount| **amount > 0)
                .count(),
        )
        .expect("at most five colors")
    }
    /// The number that a capture of the payment of a spell names.
    pub(super) fn measure(&self, capture: vizier_content_magic::TriggerCapture) -> i64 {
        use vizier_content_magic::{ManaColor, TriggerCapture};
        if capture == TriggerCapture::SpellColorsSpent {
            self.colors()
        } else if capture == TriggerCapture::SpellColoredManaSpent {
            [
                ManaColor::White,
                ManaColor::Blue,
                ManaColor::Black,
                ManaColor::Red,
                ManaColor::Green,
            ]
            .into_iter()
            .map(|color| self.spent(Some(color)))
            .sum()
        } else {
            self.total()
        }
    }

    pub(crate) fn total(&self) -> i64 {
        self.amounts.into_iter().fold(0_i64, i64::saturating_add)
    }
    pub(crate) fn spent(&self, color: Option<ManaColor>) -> i64 {
        color.map_or_else(
            || self.amounts[..5].iter().copied().max().unwrap_or(0),
            |color| {
                ManaColor::ALL
                    .into_iter()
                    .position(|c| c == color)
                    .map_or(0, |i| self.amounts[i])
            },
        )
    }
}

pub(super) fn source_payment(query: RulesQuery<'_>, source: &ObjectReference) -> CastingMana {
    query
        .reference_object(source)
        .map_or_else(CastingMana::default, |object| {
            CastingMana::from_role(&object.role)
        })
}

pub(super) fn source_count(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    color: Option<ManaColor>,
) -> i64 {
    source_payment(query, source).spent(color)
}

/// Reads the payment and current colors of this one spell. Missing information
/// is not a negative result: callers must refuse an unavailable reference.
/// Copies and objects that are no longer spells have no casting payment.
#[allow(dead_code, reason = "awaits a typed event-object query binding")]
pub(super) fn snow_of_own_color_spent(
    query: RulesQuery<'_>,
    spell: &ObjectReference,
) -> Option<bool> {
    let object = query.reference_object(spell)?;
    let ObjectRole::Spell(cast) = &object.role else {
        return Some(false);
    };
    if cast.cast_via == CastMethod::Copy {
        return Some(false);
    }
    let colors = match spell {
        ObjectReference::Live(id) => query.current_characteristics_shared(*id).ok()?.colors,
        ObjectReference::LastKnown(id) => query.last_known(*id)?.characteristics.colors,
    };
    Some(payment_has_snow_of_color(&cast.payment, colors))
}

/// Tests the provenance and kind on the same positive payment, not separate
/// snow and color totals. Colorless mana is never one of a spell's colors.
fn payment_has_snow_of_color(
    payment: &PaymentRecord,
    colors: vizier_content_magic::ColorSet,
) -> bool {
    payment.payments.iter().any(|paid| {
        if !paid.snow || paid.amount <= GameInt::ZERO {
            return false;
        }
        let color = match paid.kind {
            ManaKind::White => ManaColor::White,
            ManaKind::Blue => ManaColor::Blue,
            ManaKind::Black => ManaColor::Black,
            ManaKind::Red => ManaColor::Red,
            ManaKind::Green => ManaColor::Green,
            ManaKind::Colorless => return false,
        };
        colors.contains(color)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{CostComponentId, Payment, RuleTag, RulesSource};
    use vizier_core::EventSeq;
    #[test]
    fn snow_of_spell_color_uses_the_same_positive_payment() {
        let make = |kind, snow, amount| Payment {
            requirement: CostComponentId(0),
            source: RulesSource::Rule(RuleTag(0)),
            produced_by: EventSeq(0),
            amount: GameInt::from(amount),
            riders: Vec::new(),
            kind,
            snow,
            restrictions: Vec::new(),
        };
        let mut green = vizier_content_magic::ColorSet::default();
        green.insert(ManaColor::Green);
        let payment = |payments| PaymentRecord { payments };
        assert!(payment_has_snow_of_color(
            &payment(vec![make(ManaKind::Green, true, 1)]),
            green,
        ));
        assert!(!payment_has_snow_of_color(
            &payment(vec![
                make(ManaKind::Green, false, 1),
                make(ManaKind::Blue, true, 1)
            ]),
            green,
        ));
        assert!(!payment_has_snow_of_color(
            &payment(vec![make(ManaKind::Colorless, true, 2)]),
            green,
        ));
        assert!(!payment_has_snow_of_color(
            &payment(vec![make(ManaKind::Green, true, 0)]),
            green,
        ));
        assert!(!payment_has_snow_of_color(
            &payment(vec![make(ManaKind::Green, true, 1)]),
            vizier_content_magic::ColorSet::default(),
        ));
        // A different spell's qualifying payment is never part of this one.
        let first = payment(vec![make(ManaKind::Green, true, 1)]);
        let second = payment(vec![make(ManaKind::Green, false, 1)]);
        assert!(payment_has_snow_of_color(&first, green));
        assert!(!payment_has_snow_of_color(&second, green));
        let mut blue_green = green;
        blue_green.insert(ManaColor::Blue);
        assert!(payment_has_snow_of_color(
            &payment(vec![make(ManaKind::Blue, true, 1)]),
            blue_green,
        ));
    }

    pub(crate) fn actual_mana_thresholds_sum_fragments_and_exclude_colorless() {
        let payments = [
            (ManaKind::Blue, 1),
            (ManaKind::Blue, 2),
            (ManaKind::White, 2),
            (ManaKind::Colorless, 8),
            (ManaKind::Red, 0),
        ]
        .into_iter()
        .map(|(kind, amount)| Payment {
            requirement: CostComponentId(0),
            source: RulesSource::Rule(RuleTag(0)),
            produced_by: EventSeq(0),
            amount: GameInt::from(amount),
            riders: Vec::new(),
            kind,
            snow: false,
            restrictions: Vec::new(),
        })
        .collect();
        let payment = PaymentRecord { payments };
        assert_eq!(
            CastingMana::from_payment(&payment).spent(Some(ManaColor::Blue)),
            3
        );
        assert_eq!(
            CastingMana::from_payment(&payment).spent(Some(ManaColor::White)),
            2
        );
        assert_eq!(
            CastingMana::from_payment(&payment).spent(Some(ManaColor::Red)),
            0
        );
        assert_eq!(CastingMana::from_payment(&payment).spent(None), 3);
        assert_eq!(
            CastingMana::from_payment(&PaymentRecord {
                payments: Vec::new()
            })
            .spent(None),
            0
        );
    }
}

#[cfg(test)]
#[path = "mana_spent_opus_tests.rs"]
pub(in crate::game) mod opus_tests;
