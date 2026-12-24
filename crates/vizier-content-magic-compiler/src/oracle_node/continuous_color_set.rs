//! A resolving effect that gives an object a new set of colors, which can be
//! none (rules 105.2 and 105.3).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::ContributionKind;

use super::{Change, Emission};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

/// One contribution holds the color mask. "Becomes" replaces the colors and
/// "in addition" adds to them (rule 105.3). The work is linear in the printed
/// colors, which are at most five.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    mode: &ir::ChangeMode,
    colors: &[ir::ManaColor],
) -> Lowered<Change> {
    lowering.each("colors", colors, |lowering, color| {
        crate::oracle_node::vocabulary::color(lowering, color)
    })?;
    // Colorless is not a color (rule 105.2c), and a repeat is not a set.
    let mask = crate::oracle_node::static_ability::color_mask(colors);
    let (kind, mask) = match (mode, mask) {
        (ir::ChangeMode::Set, Some(mask)) => (ContributionKind::SetColorSet, mask),
        (ir::ChangeMode::Add, Some(mask)) if mask != 0 => (ContributionKind::AddColorSet, mask),
        (ir::ChangeMode::Set | ir::ChangeMode::Add, _) => {
            return Err(lowering.refuse("Change", change, NodeCapability::Slot("literal colors")));
        }
    };
    // One to four colors are color words, which a text change can replace
    // (rule 612.2). A spell reads its live text. A nonmodal activated or
    // triggered ability keeps the words it had as it was put on the stack
    // (rule 113.7a); the engine stores them for it. "Colorless" and "all
    // colors" name no color word.
    let spell = scope.resolution == Resolution::Spell || scope.spell_mode;
    if mask != 0 && mask != 0b1_1111 && !spell {
        let missing = match scope.resolution {
            Resolution::Activated => None,
            Resolution::Triggered if scope.own_trigger => None,
            Resolution::Triggered => Some("color word snapshot of a delayed or reflexive trigger"),
            Resolution::Spell | Resolution::Other => Some("color word snapshot of a modal ability"),
        };
        if let Some(missing) = missing {
            return Err(lowering.refuse("Change", change, NodeCapability::Engine(missing)));
        }
        // The engine reads one set of words for each ability.
        if std::mem::replace(&mut scope.color_words_bound, true) {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("second color word snapshot of one ability"),
            ));
        }
    }
    Ok(Change {
        kind: Emission::Contribution(kind),
        values: Vec::new(),
        constants: Some(vec![i64::from(mask)]),
    })
}
