//! Hexproof and shroud of a player, an additional vote and the two rules about unspent
//! mana (rules 106.4, 500.5, 701.38 and 702.18a). Each is one restriction
//! with integer operands.
//!
//! Work: one pass over the named mana types.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::RestrictionKind;

/// White, blue, black, red, green and colorless, as the engine numbers them.
fn mana_type(color: &ir::ManaColor) -> Option<i64> {
    match color {
        ir::ManaColor::White => Some(0),
        ir::ManaColor::Blue => Some(1),
        ir::ManaColor::Black => Some(2),
        ir::ManaColor::Red => Some(3),
        ir::ManaColor::Green => Some(4),
        ir::ManaColor::Colorless => Some(5),
        ir::ManaColor::Chosen => None,
    }
}

/// The restriction and its operands. `None` is another rule or another set of
/// players.
pub(super) fn rule(
    rule: &ir::PlayerRule,
    controller: bool,
    everyone: bool,
) -> Option<(RestrictionKind, Vec<i64>)> {
    if !(controller || everyone) {
        return None;
    }
    let players = i64::from(everyone);
    if let ir::PlayerRule::GrantKeyword(ir::PlayerKeyword::Shroud) = rule {
        controller.then(|| (RestrictionKind::ControllerHasShroud, Vec::new()))
    } else if let ir::PlayerRule::GrantKeyword(ir::PlayerKeyword::Hexproof) = rule {
        let kind = if everyone {
            RestrictionKind::PlayersHaveHexproof
        } else {
            RestrictionKind::ControllerHasHexproof
        };
        Some((kind, Vec::new()))
    } else if let ir::PlayerRule::AdditionalVote { optional } = rule {
        controller.then(|| {
            let optional = i64::from(*optional);
            (RestrictionKind::AdditionalVote, vec![optional])
        })
    } else if let ir::PlayerRule::RetainMana { colors } = rule {
        let types = if let Some(colors) = colors {
            let mut types = 0;
            for color in colors {
                types |= 1_i64 << mana_type(color)?;
            }
            types
        } else {
            0b11_1111
        };
        (types > 0).then(|| (RestrictionKind::KeepsUnspentMana, vec![players, types]))
    } else if let ir::PlayerRule::UnspentManaBecomes(color) = rule {
        let becomes = match color {
            Some(color) => mana_type(color)?,
            None => 5,
        };
        Some((RestrictionKind::UnspentManaBecomes, vec![players, becomes]))
    } else {
        None
    }
}
