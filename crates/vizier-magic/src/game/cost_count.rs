//! A spell or activation cost change for each one that its ability counts: a spell's own
//! reduction, or an adjustment that a permanent makes.
//!
//! The total cost is determined before mana abilities and any payment (rule
//! 601.2f), so a permanent that the payment then sacrifices still counts. One
//! cost calculation runs one read-only program, linear in the objects that it
//! counts. The spell has left the zone it is cast from (rule 601.2a), so the
//! program does not see it there.

use vizier_content_magic::{
    ColoredCostReduction, ProgramId, StaticCostModifier, StaticGenericCostModification,
};
use vizier_core::{ObjectId, PlayerId};

use super::{MagicEngine, condition_program};
use crate::state::ObjectReference;

/// `generic` for each one of the count, as a reduction of the spell's own
/// cost. `None` is a count that cannot be made, so the cost is unknown.
pub(super) fn modification(
    engine: &MagicEngine,
    generic: u32,
    register: u16,
    program: ProgramId,
    caster: PlayerId,
    spell: ObjectId,
) -> Option<StaticGenericCostModification> {
    Some(StaticGenericCostModification::Reduce {
        amount: amount(
            engine,
            generic,
            register,
            program,
            caster,
            spell,
            Some(spell),
        )?,
        minimum_total_mana: 0,
    })
}

/// The colored mana that `modifier` removes, for each one of its count if it
/// has one. `None` is a count that cannot be made; `Some(None)` is a modifier
/// that removes no colored mana.
#[expect(
    clippy::option_option,
    reason = "a count that fails differs from no colored reduction"
)]
pub(super) fn colored_units(
    engine: &MagicEngine,
    modifier: StaticCostModifier<'_>,
    program: Option<ProgramId>,
    caster: Option<PlayerId>,
    spell: Option<ObjectId>,
) -> Option<Option<ColoredCostReduction>> {
    if let StaticCostModifier::SelfSpellReductionByCount {
        register,
        colored: Some(mut colored),
        ..
    } = modifier
    {
        let spell = spell?;
        let count = amount(engine, 1, register, program?, caster?, spell, Some(spell))?;
        let count = u8::try_from(count).unwrap_or(u8::MAX);
        colored.units = colored.units.map(|units| units.saturating_mul(count));
        return Some((count > 0).then_some(colored));
    }
    if let StaticCostModifier::FilteredSpellAdjustment { colored, .. }
    | StaticCostModifier::SelfSpellReductionIfCondition { colored, .. }
    | StaticCostModifier::SelfSpellReductionIfTargetMatches { colored, .. } = modifier
    {
        return Some(colored);
    }
    Some(None)
}

/// The adjustment of the permanent `source` for each one of its count. The
/// count is relative to the source and its controller, and it does not see
/// the `spell` that is cast.
pub(super) fn adjustment(
    engine: &MagicEngine,
    generic: u32,
    increase: bool,
    register: u16,
    program: ProgramId,
    source: ObjectId,
    spell: ObjectId,
) -> Option<StaticGenericCostModification> {
    let controller = engine.controller(source)?;
    let amount = amount(
        engine,
        generic,
        register,
        program,
        controller,
        source,
        Some(spell),
    )?;
    Some(if increase {
        StaticGenericCostModification::Increase(amount)
    } else {
        StaticGenericCostModification::Reduce {
            amount,
            minimum_total_mana: 0,
        }
    })
}

/// An activation leaves its source on the battlefield. Count it too if it
/// satisfies the predicate (rules 602.2b and 601.2f).
pub(super) fn activation_reduction(
    engine: &MagicEngine,
    generic: u32,
    register: u16,
    program: ProgramId,
    source: ObjectId,
) -> Option<StaticGenericCostModification> {
    let controller = engine.controller(source)?;
    Some(StaticGenericCostModification::Reduce {
        amount: amount(engine, generic, register, program, controller, source, None)?,
        minimum_total_mana: 0,
    })
}

fn amount(
    engine: &MagicEngine,
    generic: u32,
    register: u16,
    program: ProgramId,
    player: PlayerId,
    source: ObjectId,
    spell: Option<ObjectId>,
) -> Option<u32> {
    let query = engine.rules_query();
    let query = match spell {
        Some(spell) => query.without_announced_spell(spell),
        None => query,
    };
    let counted = condition_program::count(
        query,
        program,
        register,
        &ObjectReference::Live(source),
        player,
    )
    .ok()?;
    // A negative count is zero (rule 107.1b).
    let count = u32::try_from(counted.max(0)).unwrap_or(u32::MAX);
    Some(generic.saturating_mul(count))
}

#[cfg(test)]
#[path = "cost_count_tests.rs"]
pub(crate) mod tests;
