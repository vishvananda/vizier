//! Owner of `ir::ManaUse`: what each unit of produced mana may be spent on
//! (CR 106.6).
use oracle_ir_grammar::model::ir;

use crate::{
    ManaSpendAtom, ManaSpendFact as Fact, ManaSpendQualitySpec as Quality,
    ManaSpendRestrictionSpec as Restriction,
};

#[path = "mana_predicate.rs"]
mod predicate;
pub(crate) use predicate::{restriction_gap, spend_restriction, spend_trigger};

use super::super::{
    bindings::{EventPlayer, Extent, Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    replacement::EntryChoice,
};

/// Whether the restriction of this production reaches its units. Each unit
/// that the ability adds carries it (rule 106.6).
pub(super) fn carries(scope: &Scope, mana: &ir::ManaProduction) -> bool {
    // The restriction belongs to the definition, so the position of the
    // instruction does not matter. The frame admits one production beside it.
    match scope.resolution {
        Resolution::Activated => scope.owns_program || scope.extent == Extent::Whole,
        // A resolution-time color choice has its own continuation.
        // The definition restricts every unit of the resolution, so each
        // choice of color carries it.
        Resolution::Spell => {
            scope.owns_program
                || scope.extent == Extent::Whole
                    && matches!(mana, ir::ManaProduction::Repeat { production, .. }
                        if matches!(production.as_ref(), ir::ManaProduction::ChooseOne(_)))
        }
        // A triggered mana ability uses no stack and has its own readers.
        Resolution::Triggered => {
            scope.owns_program && !matches!(scope.event_player, EventPlayer::ManaActivator { .. })
        }
        // A complete spell mode can carry the rule if every mode adding
        // mana agrees. The modal frame checks the siblings before linking.
        Resolution::Other => scope.spell_mode && scope.extent == Extent::Whole,
    }
}

/// Whether a unit must read the creature type chosen for its source.
pub(super) fn reads_chosen_type(restriction: &Restriction) -> bool {
    let chosen = ManaSpendAtom::Quality(Quality::Fact(Fact::ChosenCreatureType));
    matches!(restriction, Restriction::Predicate(spec)
        if spec.terms.iter().flatten().any(|term| term.atom == chosen))
}

/// Only the source's own entry choice gives "the chosen type" a value
/// (rule 607.2d).
pub(super) fn check_chosen_type(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    restriction: &Restriction,
) -> Lowered<()> {
    if !reads_chosen_type(restriction)
        || lowering.single_entry_value() == Some(crate::EntryValueKind::CreatureType)
        || lowering.entry_value == Some(EntryChoice::CreatureTypeAndColor)
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("a chosen type without this entry choice"),
    ))
}
