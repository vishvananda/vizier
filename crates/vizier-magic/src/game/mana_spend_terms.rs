//! Predicate terms and riders of restricted mana, read as a payment is made
//! (CR 106.6, 601.2f-h).
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    ManaPayments, ManaSpendAtom, ManaSpendQuality, ManaSpendRestrictionDefinition as Restriction,
    ManaSpendSubjectFact, ManaSpendTerm, SpellManaSource,
};

use super::{ManaSpendKind, SpendTraits};
use crate::state::{ManaRiderId, ManaUnit};

/// The payment bit of a spend kind, with what it pays for where that has
/// characteristics.
fn payment(kind: &ManaSpendKind) -> (u8, Option<&SpendTraits>) {
    match kind {
        ManaSpendKind::Spell(traits)
        | ManaSpendKind::SpellWithObject(traits, _)
        | ManaSpendKind::EquipmentSpellWithObject(traits, _) => (ManaPayments::CAST, Some(traits)),
        ManaSpendKind::ActivatedAbility(traits) | ManaSpendKind::EquipAbility(traits) => (
            if traits.permanent {
                ManaPayments::ACTIVATE_PERMANENT
            } else {
                ManaPayments::ACTIVATE_ELSEWHERE
            },
            Some(traits),
        ),
        ManaSpendKind::CumulativeUpkeep => (ManaPayments::CUMULATIVE_UPKEEP, None),
        ManaSpendKind::UnlockDoor => (ManaPayments::UNLOCK_DOOR, None),
        ManaSpendKind::TurnFaceUp(traits) => (ManaPayments::TURN_FACE_UP, Some(traits)),
        ManaSpendKind::Foretell => (ManaPayments::FORETELL, None),
        ManaSpendKind::Other | ManaSpendKind::OtherWithX => (ManaPayments::OTHER, None),
    }
}

/// Whether the atom, negated or not, is true. What is unknown is never true.
fn holds(
    atom: ManaSpendAtom<ManaSpendQuality>,
    negated: bool,
    traits: Option<&SpendTraits>,
) -> bool {
    match atom {
        ManaSpendAtom::Quality(ManaSpendQuality::Any) => !negated,
        ManaSpendAtom::Quality(quality) => traits.is_some_and(|traits| {
            // Unknown characteristics are never taken to lack a quality.
            (!negated || traits.colors.is_some()) && traits.has(quality) != negated
        }),
        ManaSpendAtom::Subject(fact) => traits
            .and_then(|traits| traits.subject.get(fact))
            .is_some_and(|value| value != negated),
    }
}

/// Whether the cost that is paid contains {X} (rule 107.3).
fn cost_has_x(kind: &ManaSpendKind) -> bool {
    match kind {
        ManaSpendKind::OtherWithX => true,
        ManaSpendKind::Spell(traits)
        | ManaSpendKind::SpellWithObject(traits, _)
        | ManaSpendKind::EquipmentSpellWithObject(traits, _)
        | ManaSpendKind::ActivatedAbility(traits)
        | ManaSpendKind::EquipAbility(traits)
        | ManaSpendKind::TurnFaceUp(traits) => {
            traits.subject.get(ManaSpendSubjectFact::CostHasX) == Some(true)
        }
        ManaSpendKind::CumulativeUpkeep
        | ManaSpendKind::UnlockDoor
        | ManaSpendKind::Foretell
        | ManaSpendKind::Other => false,
    }
}

/// A fact of the cost is read from the payment and not from what it pays for.
fn term_holds(
    term: ManaSpendTerm<ManaSpendQuality>,
    kind: &ManaSpendKind,
    colorless_in_cost: bool,
) -> bool {
    let (paid, traits) = payment(kind);
    term.payments & paid != 0
        && match term.atom {
            ManaSpendAtom::Subject(ManaSpendSubjectFact::CostHasColorless) => {
                colorless_in_cost != term.negated
            }
            ManaSpendAtom::Subject(ManaSpendSubjectFact::CostHasX) => {
                cost_has_x(kind) != term.negated
            }
            ManaSpendAtom::Subject(_) | ManaSpendAtom::Quality(_) => {
                holds(term.atom, term.negated, traits)
            }
        }
}

/// The terms on a unit are a disjunction of conjunctions, one per group. A
/// unit without any is not limited by them. An ID that decodes to no
/// restriction permits nothing. Bounded by the restrictions one ability prints.
pub(super) fn allow(unit: &ManaUnit, kind: &ManaSpendKind, colorless_in_cost: bool) -> bool {
    let (mut present, mut failed) = (0_u16, 0_u16);
    for restriction in &unit.restrictions {
        match restriction.definition() {
            Some(Restriction::Term(term)) => {
                let bit = 1_u16 << term.group;
                present |= bit;
                if !term_holds(term, kind, colorless_in_cost) {
                    failed |= bit;
                }
            }
            // It limits the cost a unit pays, not the payment.
            // The second is a note that only the spell's own rule reads.
            Some(Restriction::NotForGenericCosts | Restriction::ProducedBy(_)) => {}
            Some(Restriction::Rider(_)) | None => return false,
        }
    }
    present == 0 || present & !failed != 0
}

/// Whether the unit's producer is one that the spell accepts. What stands
/// for mana (convoke, delve) never comes here.
pub(super) fn producer_allows(unit: &ManaUnit, kind: &ManaSpendKind) -> bool {
    let (_, traits) = payment(kind);
    match traits.and_then(|traits| traits.spell.paid_only_with) {
        None => true,
        Some(SpellManaSource::NoMana) => false,
        Some(SpellManaSource::Only(producer)) => unit
            .restrictions
            .iter()
            .any(|restriction| restriction.definition() == Some(Restriction::ProducedBy(producer))),
    }
}

/// The effects that a payment with this unit takes to what it pays for: each
/// rider whose condition the spell meets, without its condition.
pub(super) fn riders_paid(riders: &[ManaRiderId], kind: &ManaSpendKind) -> Vec<ManaRiderId> {
    let mut paid = Vec::new();
    for rider in riders {
        let Some(definition) = rider.definition() else {
            continue;
        };
        let met = definition.spell.is_none_or(|spell| {
            let (payment, traits) = payment(kind);
            payment == ManaPayments::CAST
                && spell.card_type.is_none_or(|card_type| {
                    traits.is_some_and(|traits| traits.card_types.contains(&card_type))
                })
                && holds(ManaSpendAtom::Quality(spell.quality), spell.negated, traits)
        });
        let applied = ManaRiderId::applied(definition.effect);
        if met && !paid.contains(&applied) {
            paid.push(applied);
        }
    }
    paid.sort_unstable();
    paid
}
