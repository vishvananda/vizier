//! Nonmana splice payments share the existing selected-object and life costs.
use oracle_ir_grammar::model::ir;

use crate::{
    AdditionalCostExtension, AdditionalCostSpec, NumberExpr, StaticControllerScope,
    StaticObjectRelation, Supertype, TargetSpecControllerRelation, TargetSpecOwnerRelation,
    TargetSpecPredicate,
};

pub(in crate::compiler) fn graveyard_exile<'a>(
    selections: &'a [ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<(&'a ir::ObjectFilter, u16)> {
    let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    else {
        return None;
    };
    if !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    let [selection] = selections else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
        filter,
    } = &selection.objects
    else {
        return None;
    };
    Some((filter, quantity(selection.choose.as_ref()?)?))
}

pub(in crate::compiler) fn lower(cost: &ir::Cost) -> Option<AdditionalCostSpec> {
    use ir::CostPart;
    Some(match cost.parts.as_slice() {
        [
            CostPart::Sacrifice {
                objects,
                choose: Some(choose),
            },
        ] => {
            let count = quantity(choose)?;
            let predicate = permanent_predicate(permanent_filter(objects)?)?;
            if count == 1 {
                AdditionalCostSpec::Sacrifice(predicate)
            } else {
                AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificePermanents {
                    predicate,
                    count,
                })
            }
        }
        [
            CostPart::Move {
                selections,
                destination,
            },
        ] => fixed_move(selections, destination)?,
        [CostPart::PlayerAction { player, body }] if one_opponent(player) => {
            let ir::Operation::GainLife {
                players: ir::PlayerSet::One(recipient),
                amount: ir::Expr::Constant(amount),
            } = super::single_operation(body)?
            else {
                return None;
            };
            if !one_opponent(recipient) {
                return None;
            }
            let amount = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
            AdditionalCostSpec::GainLife {
                recipient: TargetSpecPredicate::OpponentPlayer,
                amount: NumberExpr::Constant(i64::from(amount)),
            }
        }
        _ => return None,
    })
}

pub(in crate::compiler) fn fixed_move(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<AdditionalCostSpec> {
    let cost = if let ir::MovementDestination::OwnersHand(arrival) = destination {
        if !arrival.counters.is_empty() || !arrival.states.is_empty() {
            return None;
        }
        let [selection] = selections else {
            return None;
        };
        AdditionalCostExtension::ReturnPermanentsToHand {
            predicate: permanent_predicate(controlled_permanent_filter(&selection.objects)?)?,
            count: NumberExpr::Constant(i64::from(quantity(selection.choose.as_ref()?)?)),
        }
    } else {
        let (ir::ObjectFilter::Any, count) = graveyard_exile(selections, destination)? else {
            return None;
        };
        AdditionalCostExtension::ExileCardsFromYourGraveyard { count }
    };
    Some(AdditionalCostSpec::Extension(cost))
}

fn quantity(count: &ir::Count) -> Option<u16> {
    let ir::Count::Exactly(ir::Expr::Constant(count)) = count else {
        return None;
    };
    u16::try_from(*count).ok().filter(|count| *count > 0)
}

fn one_opponent(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::OneOf(players) if matches!(players.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
}

fn permanent_filter(objects: &ir::ObjectSet) -> Option<&ir::ObjectFilter> {
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects
    else {
        return None;
    };
    Some(filter)
}

fn controlled_permanent_filter(objects: &ir::ObjectSet) -> Option<&ir::ObjectFilter> {
    use ir::{ObjectFilter, PlayerRef::AbilityController, PlayerSet::One};
    let filter = permanent_filter(objects)?;
    if matches!(filter, ObjectFilter::ControlledBy(One(AbilityController))) {
        return Some(&ObjectFilter::Any);
    }
    let ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    let ([ObjectFilter::ControlledBy(One(AbilityController)), filter]
    | [filter, ObjectFilter::ControlledBy(One(AbilityController))]) = filters.as_slice()
    else {
        return None;
    };
    Some(filter)
}

fn permanent_predicate(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    let selector = if let ir::ObjectFilter::Subtype(subtype) = filter
        && let Some(land) = super::mechanics::land_label(subtype)
    {
        let mut selector = super::permanents::permanent_selector(&ir::ObjectFilter::Any)?;
        selector.subtypes.push(land.to_owned());
        selector
    } else {
        super::permanents::permanent_selector(filter)?
    };
    target_from_static_selector(selector)
}

fn target_from_static_selector(
    selector: crate::StaticPermanentSelector,
) -> Option<TargetSpecPredicate> {
    if selector.tapped.is_some()
        || selector.blocking
        || selector.source_tapped.is_some()
        || selector.with_counter.is_some()
    {
        return None;
    }
    if selector.color.is_none()
        && selector.subtypes.is_empty()
        && selector.supertype.is_none()
        && selector.excluded_permanent_types.is_empty()
        && selector.controller == StaticControllerScope::Any
        && selector.tapped.is_none()
        && !selector.attacking
        && selector.object_relation == StaticObjectRelation::Any
    {
        return Some(if selector.permanent_types.is_empty() {
            TargetSpecPredicate::Permanent
        } else {
            TargetSpecPredicate::PermanentTypes(selector.permanent_types)
        });
    }
    Some(TargetSpecPredicate::PermanentCharacteristics {
        required_types: selector.permanent_types,
        required_colors: selector
            .color
            .filter(|_| !selector.color_negated)
            .into_iter()
            .collect(),
        required_subtypes: selector.subtypes,
        required_keywords: Vec::new(),
        required_supertypes: selector
            .supertype
            .map(Supertype::oracle_name)
            .into_iter()
            .map(str::to_owned)
            .collect(),
        excluded_types: selector.excluded_permanent_types,
        excluded_colors: selector
            .color
            .filter(|_| selector.color_negated)
            .into_iter()
            .collect(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: match selector.controller {
            StaticControllerScope::EnchantedPlayer => return None,
            StaticControllerScope::Any => TargetSpecControllerRelation::Any,
            StaticControllerScope::SourceController => {
                TargetSpecControllerRelation::SourceController
            }
            StaticControllerScope::OpponentOfSourceController => {
                TargetSpecControllerRelation::OpponentOfSourceController
            }
        },
        owner: TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: selector.attacking.then_some(true),
        exclude_source: selector.object_relation == StaticObjectRelation::OtherThanSource,
        comparisons: Vec::new(),
    })
}
