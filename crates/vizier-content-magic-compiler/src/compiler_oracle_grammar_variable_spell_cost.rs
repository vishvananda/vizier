//! Selections whose cardinality or mana value is the caster's announced X.
use oracle_ir_grammar::model::ir;

use crate::{
    AdditionalCostExtension, AdditionalCostSpec, NumberExpr, NumberVariable, TargetSpecPredicate,
};

pub(super) fn extra_cost(part: &ir::CostPart) -> Option<AdditionalCostSpec> {
    use ir::{Comparison, CostPart, Count, Expr, NumberTest, ObjectFilter, PlayerRef, PlayerSet};
    let chosen = NumberExpr::Variable(NumberVariable::ChosenX);
    let cost = match part {
        CostPart::Keyword {
            action: ir::CostKeyword::CollectEvidence,
            amount: Some(amount),
        } => {
            let requirement = match amount {
                Expr::Constant(minimum) => {
                    vizier_content_magic::EvidenceRequirement::Fixed(u16::try_from(*minimum).ok()?)
                }
                Expr::Earlier {
                    what: ir::EarlierObjects::Targeted,
                    measure: ir::ObjectMeasure::Total(ir::Property::ManaValue),
                    result: None,
                    filter: None,
                    by: None,
                } => vizier_content_magic::EvidenceRequirement::TargetManaValue,
                _ => return None,
            };
            AdditionalCostExtension::CollectEvidence(requirement)
        }
        CostPart::Move {
            destination: ir::MovementDestination::OwnersHand(arrival),
            selections,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            let [
                ir::CostObjectSelection {
                    choose: Some(Count::Exactly(Expr::AnnouncedX)),
                    objects,
                },
            ] = selections.as_slice()
            else {
                return None;
            };
            let ObjectFilter::AllOf(filters) = objects.battlefield_filter()? else {
                return None;
            };
            let ([
                ObjectFilter::Subtype(kind),
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            ]
            | [
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                ObjectFilter::Subtype(kind),
            ]) = filters.as_slice()
            else {
                return None;
            };
            AdditionalCostExtension::ReturnPermanentsToHand {
                predicate: TargetSpecPredicate::PermanentSubtypes(vec![
                    super::super::mechanics::land_label(kind)?.to_owned(),
                ]),
                count: chosen,
            }
        }
        CostPart::Sacrifice {
            choose: Some(Count::Exactly(Expr::Constant(1))),
            objects,
        } => {
            let ObjectFilter::AllOf(filters) = objects.battlefield_filter()? else {
                return None;
            };
            let ([
                ObjectFilter::AnyOf(types),
                ObjectFilter::Property {
                    property: ir::Property::ManaValue,
                    test,
                },
            ]
            | [
                ObjectFilter::Property {
                    property: ir::Property::ManaValue,
                    test,
                },
                ObjectFilter::AnyOf(types),
            ]) = filters.as_slice()
            else {
                return None;
            };
            if !matches!(
                test,
                NumberTest::Compare {
                    comparison: Comparison::Equal,
                    value: Expr::AnnouncedX
                }
            ) || types.len() != 2
            {
                return None;
            }
            let mut types = types
                .iter()
                .map(super::super::target_move::type_filter)
                .collect::<Option<Vec<_>>>()?;
            types.sort_unstable();
            if types[0] == types[1] {
                return None;
            }
            AdditionalCostExtension::SacrificePermanentWithManaValue {
                predicate: TargetSpecPredicate::PermanentTypes(types),
                mana_value: chosen,
            }
        }
        _ => return None,
    };
    Some(AdditionalCostSpec::Extension(cost))
}
