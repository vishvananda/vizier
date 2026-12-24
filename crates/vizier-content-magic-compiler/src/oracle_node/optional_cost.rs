//! "As an additional cost to cast this spell, you may ..." beside a spell
//! that reads whether the cost was paid (rules 601.2b and 118.8).
//!
//! The caster announces the cost by the choice of the form of the spell.
use oracle_ir_grammar::model::ir;

use super::cast_forms;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use crate::{
    AdditionalCostExtension as Extension, AdditionalCostSpec, CastingBranchSpec, EntwineCostSpec,
    ManaCostExpr,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let cost = payment(lowering, cost)?;
    if let ir::Ability::Spell { announcement, .. } = unpaid
        && announcement.modes.is_some()
    {
        return super::entwine::optional_both(lowering, ability, cost, paid, unpaid);
    }
    let form = |lowering: &mut Lowering, spell: &ir::Ability| {
        cast_forms::body(frame::lower_ability(lowering, spell)?).ok_or_else(|| {
            lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("casting branch beside another ability"),
            )
        })
    };
    let ordinary = lowering.field("unpaid", |lowering| form(lowering, unpaid))?;
    let other = lowering.field("paid", |lowering| form(lowering, paid))?;
    super::cast_branch::forms(
        lowering,
        ability,
        ordinary,
        other,
        CastingBranchSpec::AdditionalCost(cost),
    )
    .map(NodeAbility::Spell)
}

/// The engine adds the components of the chosen form to the costs of the
/// cast. It reads a choice between costs from the fixed cost list of a spell
/// alone.
fn payment(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<EntwineCostSpec> {
    let none = ManaCostExpr {
        symbols: Vec::new(),
    };
    let (mana_cost, additional_costs) = match cost.parts.as_slice() {
        [ir::CostPart::Behold { .. }] => (
            none,
            vec![super::cost::behold_payment(lowering, cost, false)?],
        ),
        [
            part @ ir::CostPart::Keyword {
                action: ir::CostKeyword::Blight,
                amount: Some(ir::Expr::Constant(amount)),
            },
        ] => {
            let Some(amount) = u16::try_from(*amount).ok().filter(|amount| *amount > 0) else {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Slot("blight amount"),
                ));
            };
            (
                none,
                vec![AdditionalCostSpec::Extension(Extension::Blight(amount))],
            )
        }
        [part @ ir::CostPart::Waterbend(symbols)] => {
            // The cost list holds a fixed amount.
            let Some(waterbend) = super::cost::waterbend_cast(symbols) else {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Slot("generic waterbend cost"),
                ));
            };
            (none, vec![waterbend])
        }
        _ => super::mechanic_cast::nonmana_cost::lower(lowering, cost)?,
    };
    let payable = additional_costs.iter().all(|component| {
        matches!(
            component,
            AdditionalCostSpec::Sacrifice(_)
                | AdditionalCostSpec::PayLife(_)
                | AdditionalCostSpec::Extension(
                    Extension::SacrificePermanents { .. }
                        | Extension::Blight(_)
                        | Extension::Waterbend(_)
                        | Extension::Behold {
                            hand_only: false,
                            grants_flash: false,
                            or_pay: None,
                            ..
                        }
                )
        )
    });
    if !payable {
        return Err(lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("an optional additional cost of this component"),
        ));
    }
    Ok(EntwineCostSpec {
        mana_cost,
        additional_costs,
    })
}
