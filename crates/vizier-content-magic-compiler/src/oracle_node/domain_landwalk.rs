//! "For each basic land type among lands you control, this creature has
//! landwalk of that type." Landwalk of a land type is one ability (rule
//! 702.14a), so a grant over a set of types is one grant of each of the five
//! basic land types (rule 305.6) under the condition that a land of the set
//! has it.
//!
//! Work: five static abilities for each such printed ability.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::SubType;

use crate::gather::Gather as _;

use super::context::{Lowered, Lowering};
use super::frame::{self, NodeAbility};
use super::group;

/// `None` when `ability` is no such grant.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Option<Lowered<NodeAbility>> {
    let ir::Ability::Static {
        kind,
        affected,
        changes,
    } = ability
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(ir::Keyword::Landwalk(filter))] = changes.as_slice() else {
        return None;
    };
    let ir::ObjectFilter::SharesWithAny {
        property: ir::DistinctProperty::BasicLandTypes,
        with,
    } = filter.as_ref()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        filter: among,
        kind: domain,
        scope,
    } = with.as_ref()
    else {
        return None;
    };
    let grants: Vec<ir::Ability> = [
        SubType::Plains,
        SubType::Island,
        SubType::Swamp,
        SubType::Mountain,
        SubType::Forest,
    ]
    .into_iter()
    .map(|land| {
        let held = ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::Subtype(land.clone()),
                among.clone(),
            ]),
            kind: domain.clone(),
            scope: scope.clone(),
        };
        let walk = ir::Keyword::Landwalk(Box::new(ir::ObjectFilter::Subtype(land)));
        ir::Ability::Conditional {
            condition: ir::Condition::Compare {
                left: ir::Expr::CountObjects(Box::new(held)),
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(1),
                },
            },
            then: vec![ir::Ability::Static {
                kind: kind.clone(),
                affected: affected.clone(),
                changes: vec![ir::Change::GrantKeyword(walk)],
            }],
            otherwise: Vec::new(),
        }
    })
    .gather();
    let parts = grants
        .iter()
        .map(|grant| {
            frame::lower_ability(lowering, grant)
                .map(|node| group::part(node, group::PartRole::Printed))
        })
        .collect::<Lowered<Vec<_>>>();
    Some(parts.map(group::printed_parts))
}
