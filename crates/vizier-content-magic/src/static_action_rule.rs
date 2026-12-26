//! A rule that runs a body in place of a keyword action of a creature that its
//! controller controls (rules 614.1a and 614.6), such as "If a creature you
//! control would explore, instead you scry 1, then that creature explores".
//! Its program is two constants: the action, and whether the body is only that
//! action again.
//!
//! Work: constant.

use vizier_rules::{Operation, RestrictionKind};

use crate::{StaticRestriction, StaticRestrictionError};

/// A keyword action that a body can replace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacedAction {
    Explore,
    Connive,
}

impl ReplacedAction {
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Explore => 0,
            Self::Connive => 1,
        }
    }

    const fn from_operand(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::Explore),
            1 => Some(Self::Connive),
            _ => None,
        }
    }
}

/// `None` is another restriction.
pub(crate) fn restriction(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt {
            out: first,
            value: action,
        },
        Operation::ConstInt {
            out: second,
            value: alone,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if *kind != RestrictionKind::ReplaceKeywordActionWithBody {
        return None;
    }
    let alone = match alone {
        0 => false,
        1 => true,
        _ => return Some(Err(StaticRestrictionError)),
    };
    Some(match ReplacedAction::from_operand(*action) {
        Some(action) if inputs.as_slice() == [*first, *second] => {
            Ok(StaticRestriction::ReplaceActionWithBody { action, alone })
        }
        Some(_) | None => Err(StaticRestrictionError),
    })
}
