//! A surcharge on each mode beyond the first (rule 702.120a).
//!
//! The frame retains the ordinary per-mode targets and programs. The cost is
//! returned separately for the catalog's repeated Escalate payment slot.
use oracle_ir_grammar::model::ir;

use super::super::{cost, mechanic_cast};
use super::{Frame, Lowered, Lowering, NodeBody, NodeCapability, lower_modal};
use crate::{AdditionalCostSpec, ManaCostExpr, ManaSymbol, ability_spec::EntwineCostSpec};

pub(super) fn lower(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    selection: &ir::ModeSelection,
    program: &ir::Program,
) -> Lowered<(NodeBody, EntwineCostSpec)> {
    if frame != Frame::Spell || !valid_shape(selection) {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Slot("escalate mode rules"),
        ));
    }
    let Some(surcharge) = selection.rules.surcharge.as_ref() else {
        return Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Slot("escalate surcharge"),
        ));
    };
    let payment = lowering.field("surcharge", |lowering| lower_cost(lowering, surcharge))?;
    // Reuse the mode owner's ordinary binding and metadata checks. Only the
    // already-lowered surcharge is removed from the local selection.
    let mut plain = selection.clone();
    plain.rules.surcharge = None;
    let body = lower_modal(lowering, frame, announcement, &plain, program)?;
    Ok((body, payment))
}

fn valid_shape(selection: &ir::ModeSelection) -> bool {
    let Ok(count) = u16::try_from(selection.options.len()) else {
        return false;
    };
    (2..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&count)
        && matches!(selection.count.minimum, ir::Expr::Constant(1))
        && matches!(selection.count.maximum, ir::Expr::Constant(max) if max == i64::from(count))
        && selection.rules.repetition == ir::ModeRepetition::OnceEach
        && selection
            .options
            .iter()
            .all(|mode| mode.weight == 1 && mode.announcement.modes.is_none())
}

fn lower_cost(lowering: &mut Lowering, payment: &ir::Cost) -> Lowered<EntwineCostSpec> {
    let [part] = payment.parts.as_slice() else {
        return Err(lowering.refuse("Cost", payment, NodeCapability::Slot("escalate payment")));
    };
    if let ir::CostPart::Mana(symbols) = part {
        if symbols.is_empty() {
            return Err(lowering.refuse("Cost", payment, NodeCapability::Slot("escalate mana")));
        }
        let symbols = lowering.each("Mana", symbols, mechanic_cast::mana_symbol)?;
        if symbols.contains(&ManaSymbol::Variable) {
            return Err(lowering.refuse(
                "Cost",
                payment,
                NodeCapability::Slot("fixed escalate mana"),
            ));
        }
        return Ok(EntwineCostSpec {
            mana_cost: ManaCostExpr { symbols },
            additional_costs: Vec::new(),
        });
    }
    let additional = if let ir::CostPart::Discard {
        count: ir::Expr::Constant(1),
        filter: ir::ObjectFilter::Any,
        random: false,
    } = part
    {
        cost::lower_discard(
            lowering,
            part,
            &ir::Expr::Constant(1),
            &ir::ObjectFilter::Any,
            false,
        )?
    } else if let ir::CostPart::ChangeTapState {
        selections,
        tapped: true,
        symbol: false,
    } = part
    {
        let Some(predicate) = cost::tap_payment(selections) else {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Slot("escalate tap payment"),
            ));
        };
        AdditionalCostSpec::Exhaust(predicate)
    } else {
        return Err(lowering.refuse("CostPart", part, NodeCapability::Slot("escalate payment")));
    };
    Ok(EntwineCostSpec {
        mana_cost: ManaCostExpr {
            symbols: Vec::new(),
        },
        additional_costs: vec![additional],
    })
}

#[cfg(test)]
#[path = "escalate_tests.rs"]
mod tests;
