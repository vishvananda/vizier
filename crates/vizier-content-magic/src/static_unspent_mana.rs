//! The two rules about unspent mana (rules 106.4 and 500.5): their programs
//! are two integers and the restriction that reads them. The first names
//! every player or the controller; the second is the mana types.
//!
//! Work: constant.

use vizier_rules::{Operation, ProhibitedPlayers, RestrictionKind};

use crate::{StaticRestriction, StaticRestrictionError};

/// White, blue, black, red, green and colorless.
const UNSPENT_MANA_TYPES: u8 = 6;

/// `None` is another restriction.
pub(crate) fn restriction(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt {
            out: everyone_out,
            value: everyone,
        },
        Operation::ConstInt {
            out: types_out,
            value: types,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    let keeps = if *kind == RestrictionKind::KeepsUnspentMana {
        true
    } else if *kind == RestrictionKind::UnspentManaBecomes {
        false
    } else {
        return None;
    };
    let players = match everyone {
        0 => ProhibitedPlayers::Controller,
        1 => ProhibitedPlayers::EachPlayer,
        _ => return Some(Err(StaticRestrictionError)),
    };
    let restriction = u8::try_from(*types).ok().and_then(|types| {
        if keeps {
            (types > 0 && types < 1 << UNSPENT_MANA_TYPES)
                .then_some(StaticRestriction::KeepsUnspentMana { players, types })
        } else {
            (types < UNSPENT_MANA_TYPES).then_some(StaticRestriction::UnspentManaBecomes {
                players,
                mana_type: types,
            })
        }
    });
    Some(
        restriction
            .filter(|_| inputs.as_slice() == [*everyone_out, *types_out])
            .ok_or(StaticRestrictionError),
    )
}
