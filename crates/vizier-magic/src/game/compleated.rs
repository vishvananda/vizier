//! CR 702.150: life paid for a Phyrexian symbol of a planeswalker spell takes
//! two loyalty counters from the number with which the permanent enters.
//!
//! A copy of the spell keeps the number. To pay life for a symbol is a choice
//! that the player announces as the spell is cast (rule 601.2b), and a copy
//! copies all decisions made for the spell, its costs among them (rule
//! 707.10). Rule 702.150a names the player who cast it: for the copy that is
//! the decision it copied, as with a kicked spell. No ruling on a card says
//! otherwise in the sources of this repository.
use vizier_content_magic::{AbilityDefId, StaticOperation};
use vizier_core::ObjectId;

use super::MagicEngine;
use crate::state::{GameInt, LockedCost, ObjectRole, VariableId};

/// The announced number of Phyrexian symbols that the caster pays with life
/// (rule 601.2b). The cost of the spell keeps it beside the announced X.
const SYMBOLS_PAID_WITH_LIFE: VariableId = VariableId(u32::MAX - 1);

pub(super) fn record(cost: &mut LockedCost, symbols: u32) {
    if symbols > 0 {
        cost.chosen_variables
            .insert(SYMBOLS_PAID_WITH_LIFE, i64::from(symbols).into());
    }
}

/// A copy of the spell takes the decision with the other costs (rule 707.10).
pub(in crate::game) fn copy(original: &LockedCost, copy: &mut LockedCost) {
    if let Some(symbols) = original.chosen_variables.get(&SYMBOLS_PAID_WITH_LIFE) {
        copy.chosen_variables
            .insert(SYMBOLS_PAID_WITH_LIFE, *symbols);
    }
}

/// The loyalty with which the resolving spell `object` enters, when the
/// entering permanent has compleated (rule 702.150a).
pub(super) fn loyalty(
    engine: &MagicEngine,
    object: ObjectId,
    abilities: &[AbilityDefId],
    printed: GameInt,
) -> GameInt {
    let catalog = engine.pack.catalog();
    let compleated = abilities.iter().any(|id| {
        catalog
            .ability(*id)
            .and_then(|ability| catalog.program(ability.programs.replacement?))
            .and_then(|program| vizier_content_magic::decode_static_operation(program).ok())
            == Some(StaticOperation::Compleated)
    });
    let symbols = engine.state.objects().get(object).and_then(|state| {
        let ObjectRole::Spell(spell) = &state.role else {
            return None;
        };
        spell.cost.chosen_variables.get(&SYMBOLS_PAID_WITH_LIFE)
    });
    match symbols {
        Some(symbols) if compleated => {
            let lost = symbols
                .get()
                .saturating_mul(vizier_content_magic::compleated::LOYALTY_PER_SYMBOL);
            GameInt::new(printed.get().saturating_sub(lost).max(0))
        }
        Some(_) | None => printed,
    }
}
