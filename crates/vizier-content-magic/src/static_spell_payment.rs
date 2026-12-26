//! "Spend only mana produced by creatures to cast this spell" and "You
//! can't spend mana to cast this spell" (CR 601.2h): one integer that names
//! the source, and the restriction that reads it.
//!
//! Work: constant.

use vizier_rules::{Operation, RestrictionKind};

use crate::{SpellManaSource, StaticRestriction, StaticRestrictionError};

/// `None` is another restriction.
pub(crate) fn restriction(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellPaidOnlyWith,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if inputs.as_slice() != [*out] {
        return Some(Err(StaticRestrictionError));
    }
    Some(
        SpellManaSource::from_operand(*value)
            .map(StaticRestriction::SpellPaidOnlyWith)
            .ok_or(StaticRestrictionError),
    )
}
