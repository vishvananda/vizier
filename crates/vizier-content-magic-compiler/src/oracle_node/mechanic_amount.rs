//! The number of a keyword ability. A printed number is a constant. A number
//! that the card defines, as in "firebending X, where X is the number of
//! creatures you control", is read by the program that uses it, as the
//! ability resolves (rule 608.2h).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::Register;

use super::{Parameters, TYPE, parameter_gap};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering};

#[derive(Clone, Copy)]
pub(super) enum Amount<'a> {
    Printed(u32),
    /// The expression that the card defines the number by.
    Read(&'a ir::Expr),
}

/// The only parameter of a mechanic whose number can be either.
pub(super) fn keyword_number<'a>(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'a>,
) -> Lowered<Amount<'a>> {
    let Parameters {
        cost: None,
        amount: Some(amount),
        filter: None,
    } = parameters
    else {
        let gap = parameter_gap(parameters.amount);
        return Err(lowering.refuse(TYPE, ability, gap));
    };
    if matches!(amount, ir::Expr::Constant(_)) {
        return super::constant_amount(lowering, ability, parameters).map(Amount::Printed);
    }
    Ok(Amount::Read(amount))
}

/// The scope of a triggered program that reads its number.
pub(super) fn triggered_scope() -> Scope {
    Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    }
}

impl Amount<'_> {
    pub(super) fn emit(self, lowering: &mut Lowering, scope: &mut Scope) -> Lowered<Register> {
        match self {
            Self::Printed(value) => Ok(scope.emitter.constant(i64::from(value))),
            Self::Read(amount) => lowering.field("amount", |lowering| {
                crate::oracle_node::values::lower_int(lowering, scope, amount)
            }),
        }
    }
}
