//! A spell that announces its targets only if it was bargained (rules 702.166
//! and 601.2c). The two bodies are two forms, and the choice of the form is the
//! election. A spell with the same targets in both cases tests the paid cost in
//! its body and does not come here.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use super::group::{GroupKind, NodeGroup, NodePart};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    if !printed_cost(cost) {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("bargain cost")));
    }
    let mut form = |branch: &ir::Ability| {
        let NodeAbility::Spell(body) = frame::lower_ability(lowering, branch)? else {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("casting branch outside a spell"),
            ));
        };
        Ok(body)
    };
    let (ordinary, bargained) = (form(unpaid)?, form(paid)?);
    let body = super::cast_branch::forms(
        lowering,
        ability,
        ordinary,
        bargained,
        crate::CastingBranchSpec::Bargain,
    )?;
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Bargain",
        listed: true,
        declaration: None,
        parts: vec![NodePart::new(
            NodeAbility::Spell(body),
            "spell.bargain",
            "spell.bargain",
        )],
        catalog: None,
    })))
}

#[cfg(test)]
#[path = "bargain_tests.rs"]
mod tests;

/// Rule 702.166a: sacrifice an artifact, enchantment or token.
fn printed_cost(cost: &ir::Cost) -> bool {
    let [
        ir::CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: ir::ObjectFilter::AnyOf(kinds),
                },
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    matches!(
        kinds.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Artifact),
            ir::ObjectFilter::CardType(CardType::Enchantment),
            ir::ObjectFilter::Token,
        ]
    )
}
