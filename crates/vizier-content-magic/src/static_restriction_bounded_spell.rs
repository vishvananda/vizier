//! Decode the bounded opponent spell permission from its typed restriction.
use super::{StaticRestriction, StaticRestrictionError};
use vizier_rules::{Operation, RestrictionKind};
pub(super) fn decode(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction {
            kind: RestrictionKind::OpponentsCantCastSpellsWithManaValueAtMost,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    Some(if inputs.as_slice() == [*out] {
        u32::try_from(*value)
            .map(
                |maximum| StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { maximum },
            )
            .map_err(|_| StaticRestrictionError)
    } else {
        Err(StaticRestrictionError)
    })
}
