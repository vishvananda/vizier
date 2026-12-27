//! Rule 107.3a. An X in a mandatory additional cost can supply the
//! announced value even when the spell's mana cost is fixed.
use crate::{
    AdditionalCostExtension, AdditionalCostSpec, NumberExpr, NumberVariable, TargetSpecPredicate,
};
use oracle_ir_grammar::model::ir;

/// Only the spell that carries this payment may read its X. The face has one
/// spell and one mandatory additional cost that announces X; its other
/// abilities do not change what that spell pays.
pub(super) fn binds_spell(ordinal: usize, abilities: &[ir::Ability]) -> bool {
    use super::acquired::printed;
    if super::counted_cost::CountedPart::casting(ordinal, abilities).is_some() {
        return true;
    }
    if !matches!(
        abilities.get(ordinal).map(printed),
        Some(ir::Ability::Spell { .. })
    ) {
        return false;
    }
    let mut costs = abilities.iter().map(printed).filter_map(|ability| {
        let ir::Ability::Casting(ir::CastingRule::AdditionalCost {
            cost,
            optional: false,
            repetition: ir::CostRepetition::Once,
        }) = ability
        else {
            return None;
        };
        Some(cost)
    });
    let spells = abilities
        .iter()
        .filter(|ability| matches!(printed(ability), ir::Ability::Spell { .. }))
        .count();
    spells == 1
        && costs.any(|cost| matches!(cost.parts.as_slice(), [part] if payment(part).is_some()))
}

pub(crate) fn payment(part: &ir::CostPart) -> Option<AdditionalCostSpec> {
    use ir::{Comparison, CostPart, Count, Expr, NumberTest, ObjectFilter, PlayerRef, PlayerSet};
    let chosen = NumberExpr::Variable(NumberVariable::ChosenX);
    // "Blight X" (rule 701.68a).
    if let CostPart::Keyword {
        action: ir::CostKeyword::Blight,
        amount: Some(Expr::AnnouncedX),
    } = part
    {
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::BlightX,
        ));
    }
    // "Discard X cards" or "discard X land cards".
    if let CostPart::Discard {
        count: Expr::AnnouncedX,
        filter,
        random: false,
    } = part
    {
        let permanent_type = if matches!(filter, ObjectFilter::Any) {
            None
        } else {
            let ObjectFilter::CardType(kind) = filter else {
                return None;
            };
            Some(crate::oracle_node::vocabulary::permanent_type(kind)?)
        };
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardXCards(permanent_type),
        ));
    }
    // "Waterbend {X}" (rule 701.67a): X generic mana that helpers may pay.
    if let CostPart::Waterbend(symbols) = part
        && matches!(symbols.as_slice(), [ir::ManaSymbol::X])
    {
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::Counted {
                each: Box::new(AdditionalCostSpec::Extension(
                    AdditionalCostExtension::Waterbend(1),
                )),
                amount: vizier_content_magic::CostAmount::ChosenX,
                reduces: 0,
            },
        ));
    }
    if let CostPart::Life(Expr::AnnouncedX) = part {
        return Some(AdditionalCostSpec::PayLife(chosen));
    }
    if let CostPart::Move {
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        selections,
    } = part
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
        && matches!(
            selections.as_slice(),
            [ir::CostObjectSelection {
                choose: Some(Count::Exactly(Expr::AnnouncedX)),
                objects: ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Card,
                    scope: ir::ZoneScope::Players {
                        zone: ir::EventZone::Graveyard,
                        players: PlayerSet::One(PlayerRef::AbilityController)
                    },
                    filter: ObjectFilter::Any,
                },
            }]
        )
    {
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::ExileXCardsFromYourGraveyard,
        ));
    }
    let cost = if let CostPart::Move {
        destination: ir::MovementDestination::OwnersHand(arrival),
        selections,
    } = part
    {
        if !arrival.counters.is_empty() || !arrival.states.is_empty() {
            return None;
        }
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
                super::search::land_label(kind)?.to_owned(),
            ]),
            count: chosen,
        }
    } else if let CostPart::Sacrifice {
        choose: Some(Count::Exactly(Expr::Constant(1))),
        objects,
    } = part
    {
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
            .map(|filter| {
                let ObjectFilter::CardType(kind) = filter else {
                    return None;
                };
                super::vocabulary::permanent_type(kind)
            })
            .collect::<Option<Vec<_>>>()?;
        types.sort_unstable();
        if types[0] == types[1] {
            return None;
        }
        AdditionalCostExtension::SacrificePermanentWithManaValue {
            predicate: TargetSpecPredicate::PermanentTypes(types),
            mana_value: chosen,
        }
    } else {
        return None;
    };
    Some(AdditionalCostSpec::Extension(cost))
}
