//! Sacrifice costs paid by the declaring player for each attacking object.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::context::{Lowered, Lowering, NodeCapability};
use crate::BasicLandType;
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_rules::{Program, RestrictionKind};

/// Lower a combat cost while preserving the selected attacking objects. The
/// caller attaches the returned program to its ordinary affected selector.
pub(super) fn lower(
    lowering: &mut Lowering,
    affected: &ir::ObjectSet,
    action: &ir::ObjectAction,
    payer: &ir::PlayerRef,
    cost: &ir::Cost,
) -> Lowered<Program> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "CombatCost",
            cost,
            NodeCapability::Engine("sacrifice cost of an attack over these operands"),
        )
    };
    if !matches!(action, ir::ObjectAction::Attack(ir::AttackDefenders::Any))
        || !matches!(payer, ir::PlayerRef::DeclaringPlayer)
    {
        return Err(refuse(lowering));
    }
    let [
        ir::CostPart::Sacrifice {
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
        },
    ] = cost.parts.as_slice()
    else {
        return Err(refuse(lowering));
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| refuse(lowering))?;
    let (kind, operands) =
        if matches!(filter, ir::ObjectFilter::CardType(CardType::Land)) && count == 1 {
            // The creature with the ability, or the creatures of one color.
            if !(source_creature(lowering, affected) || colored_creatures(affected)) {
                return Err(refuse(lowering));
            }
            (
                RestrictionKind::CantAttackUnlessControllerSacrificesLand,
                vec![],
            )
        } else {
            if !source_creature(lowering, affected) {
                return Err(refuse(lowering));
            }
            let land = if let ir::ObjectFilter::Subtype(subtype) = filter {
                if matches!(subtype, SubType::Plains) {
                    Some(BasicLandType::Plains)
                } else if matches!(subtype, SubType::Island) {
                    Some(BasicLandType::Island)
                } else if matches!(subtype, SubType::Swamp) {
                    Some(BasicLandType::Swamp)
                } else if matches!(subtype, SubType::Mountain) {
                    Some(BasicLandType::Mountain)
                } else if matches!(subtype, SubType::Forest) {
                    Some(BasicLandType::Forest)
                } else {
                    None
                }
            } else {
                None
            }
            .ok_or_else(|| refuse(lowering))?;
            (
                RestrictionKind::CantAttackUnlessControllerSacrificesBasicLands,
                vec![i64::from(count), i64::from(land.runtime_bit())],
            )
        };
    Ok(crate::compiler_effects::constant_restriction_program(
        operands, kind,
    ))
}

fn source_creature(lowering: &Lowering, affected: &ir::ObjectSet) -> bool {
    lowering.source_creature && matches!(affected, ir::ObjectSet::One(ir::ObjectRef::Source))
}

fn colored_creatures(affected: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(filters),
    } = affected
    else {
        return false;
    };
    filters.len() == 2
        && filters
            .iter()
            .any(|f| matches!(f, ir::ObjectFilter::CardType(CardType::Creature)))
        && filters.iter().any(|f| {
            matches!(f, ir::ObjectFilter::Color(c) if super::vocabulary::fixed_color(c)
                .is_some_and(|c| c != crate::ManaColor::Colorless))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cost(count: i64) -> ir::Cost {
        ir::Cost {
            parts: vec![ir::CostPart::Sacrifice {
                objects: ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ir::ObjectFilter::Subtype(SubType::Island),
                },
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            }],
        }
    }
    #[test]
    fn combat_cost_colored_creatures_select_one_land_each() {
        let affected = ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::Color(ir::ManaColor::Green),
                ir::ObjectFilter::CardType(CardType::Creature),
            ]),
        };
        let mut land = cost(1);
        if let ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::Zone { filter, .. },
            ..
        } = &mut land.parts[0]
        {
            *filter = ir::ObjectFilter::CardType(CardType::Land);
        }
        let action = ir::ObjectAction::Attack(ir::AttackDefenders::Any);
        let payer = ir::PlayerRef::DeclaringPlayer;
        assert_eq!(
            lower(&mut Lowering::default(), &affected, &action, &payer, &land).unwrap(),
            crate::compiler_effects::constant_restriction_program(
                vec![],
                RestrictionKind::CantAttackUnlessControllerSacrificesLand
            )
        );
        if let ir::CostPart::Sacrifice { choose, .. } = &mut land.parts[0] {
            *choose = Some(ir::Count::Exactly(ir::Expr::Constant(2)));
        }
        assert!(lower(&mut Lowering::default(), &affected, &action, &payer, &land).is_err());
        assert!(
            lower(
                &mut Lowering::default(),
                &affected,
                &ir::ObjectAction::Block(ir::ObjectFilter::Any),
                &payer,
                &cost(1)
            )
            .is_err()
        );
    }
    #[test]
    fn combat_cost_preserves_count_payer_and_source() {
        let mut lowering = Lowering::default();
        lowering.source_creature = true;
        let source = ir::ObjectSet::One(ir::ObjectRef::Source);
        let action = ir::ObjectAction::Attack(ir::AttackDefenders::Any);
        let payer = ir::PlayerRef::DeclaringPlayer;
        let program = lower(&mut lowering, &source, &action, &payer, &cost(2)).unwrap();
        assert_eq!(
            program,
            crate::compiler_effects::constant_restriction_program(
                vec![2, i64::from(BasicLandType::Island.runtime_bit())],
                RestrictionKind::CantAttackUnlessControllerSacrificesBasicLands
            )
        );
        assert!(
            lower(
                &mut lowering,
                &source,
                &action,
                &ir::PlayerRef::AbilityController,
                &cost(2)
            )
            .is_err()
        );
        assert!(lower(&mut lowering, &source, &action, &payer, &cost(0)).is_err());
        assert!(lower(&mut Lowering::default(), &source, &action, &payer, &cost(2)).is_err());
    }
}
