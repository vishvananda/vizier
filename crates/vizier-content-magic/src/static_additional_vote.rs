//! The rule that gives its controller one more ballot (rule 701.38). Its
//! program is one integer, 1 when the ballot may be left empty.
//!
//! Work: constant.

use vizier_rules::{Operation, RestrictionKind};

use crate::{StaticRestriction, StaticRestrictionError};

/// `None` is another restriction.
pub(crate) fn restriction(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt { out, value },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if *kind != RestrictionKind::AdditionalVote {
        return None;
    }
    let optional = match value {
        0 => false,
        1 => true,
        _ => return Some(Err(StaticRestrictionError)),
    };
    Some(if inputs.as_slice() == [*out] {
        Ok(StaticRestriction::AdditionalVote { optional })
    } else {
        Err(StaticRestrictionError)
    })
}
