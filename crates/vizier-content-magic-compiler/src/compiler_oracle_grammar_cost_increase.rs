//! Global additional costs derived from the printed mana symbols of the action.

use oracle_ir_grammar::model::{ir, mtg_types::SubType};

use crate::{CostModificationSubject, compiler_cost_modifier::swamp_per_black_symbol};

use super::Lowered;

pub(super) fn spell(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    if !matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Spell,
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            filter: ir::ObjectFilter::Any,
        }
    ) {
        return None;
    }
    let [ir::Change::SpellCost(ir::SpellCostModifier::Increase(cost))] = changes else {
        return None;
    };
    let ir::Expr::CountManaSymbols { objects, colors } = repeated_swamp_sacrifice(cost)? else {
        return None;
    };
    (colors.as_slice() == [ir::ManaColor::Black]
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::One(ir::ObjectRef::Affected)
        ))
    .then(|| swamp_per_black_symbol(CostModificationSubject::Spell))
}

pub(super) fn activation(changes: &[ir::Change]) -> Option<Lowered> {
    let [
        ir::Change::PlayerRule(ir::PlayerRule::ActivationCost {
            abilities: ir::ObjectFilter::Any,
            change: ir::ActivationCostChange::Additional(cost),
            floor: None,
        }),
    ] = changes
    else {
        return None;
    };
    let ir::Expr::ActivationCostSymbols(colors) = repeated_swamp_sacrifice(cost)? else {
        return None;
    };
    (colors.as_slice() == [ir::ManaColor::Black])
        .then(|| swamp_per_black_symbol(CostModificationSubject::ActivatedAbility))
}

fn repeated_swamp_sacrifice(cost: &ir::Cost) -> Option<&ir::Expr> {
    let [ir::CostPart::Repeated { part, times }] = cost.parts.as_slice() else {
        return None;
    };
    let ir::CostPart::Sacrifice {
        choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        objects,
    } = part.as_ref()
    else {
        return None;
    };
    matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::Subtype(SubType::Swamp),
        }
    )
    .then_some(times)
}
