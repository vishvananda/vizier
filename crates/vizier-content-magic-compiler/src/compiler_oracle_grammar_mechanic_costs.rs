//! Printed parameters of named mechanics with existing execution contracts.

use oracle_ir_grammar::model::ir;

use crate::{ManaAmount, ManaSymbol, SquadCost};

use super::super::{Lowered, splice_cost};
use super::casting;

pub(super) fn firebending(amount: &ir::Expr) -> Option<Lowered> {
    let amount = match amount {
        ir::Expr::Constant(amount) => ManaAmount::Constant(u32::try_from(*amount).ok()?),
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        } => ManaAmount::SourcePower,
        _ => return None,
    };
    Some(crate::compiler_firebending::firebending(amount))
}

pub(super) fn squad(cost: &ir::Cost) -> Option<Lowered> {
    let cost = if let [
        ir::CostPart::Move {
            selections,
            destination,
        },
    ] = cost.parts.as_slice()
    {
        let (ir::ObjectFilter::Any, count) = splice_cost::graveyard_exile(selections, destination)?
        else {
            return None;
        };
        SquadCost::ExileGraveyard(count)
    } else {
        let mana = casting::parsed_mana_cost(cost)?;
        if mana.symbols.contains(&ManaSymbol::Variable) {
            return None;
        }
        SquadCost::Mana(mana)
    };
    Some((crate::compiler_squad::squad(cost), "keyword.squad", "squad"))
}
