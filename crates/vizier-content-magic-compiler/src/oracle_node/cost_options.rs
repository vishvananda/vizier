//! "As an additional cost to cast this spell, choose A or B": one cost whose
//! two forms show one object, and one resolution that reads it (rules 601.2b,
//! 608.2h and 701.4a).
//!
//! The grammar states one spell for each form of the cost. Each spell is
//! lowered with the same object of the cost, and the two results must be equal.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::BeholdQuality;
use vizier_rules::Register;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use super::payment_input::PaidObject;
use crate::{AdditionalCostExtension, AdditionalCostSpec};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    keyword: &str,
    options: &[(ir::Cost, ir::Ability)],
) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("one resolution for each casting cost"),
        )
    };
    let [(first_cost, first), (second_cost, second)] = options else {
        return Err(refuse(lowering));
    };
    let quality = if keyword == "AdditionalCost" && chooses_own_creature(first_cost) {
        if reveals_creature(second_cost) {
            BeholdQuality::Creature
        } else if chooses_warped_creature(second_cost) {
            BeholdQuality::CreatureOrWarped
        } else {
            return Err(refuse(lowering));
        }
    } else {
        return Err(refuse(lowering));
    };
    let outer = lowering.casting_input.replace(PaidObject::CastingWitness);
    let bodies = frame::spell_form(lowering, first, false)
        .and_then(|body| Ok((body, frame::spell_form(lowering, second, false)?)));
    lowering.casting_input = outer;
    let (mut body, other) = bodies?;
    if body != other || !body.additional_costs.is_empty() {
        return Err(refuse(lowering));
    }
    body.additional_costs.push(AdditionalCostSpec::Extension(
        AdditionalCostExtension::Behold {
            quality,
            or_pay: None,
            grants_flash: false,
            hand_only: false,
            exiled: false,
        },
    ));
    Ok(NodeAbility::Spell(body))
}

/// "The power of the creature you chose or the card you revealed": both
/// forms of the sentence read the object that the cost showed. `None` is
/// another expression or another cost.
pub(super) fn witness_read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Option<Lowered<Register>> {
    if scope.payment_input != Some(PaidObject::CastingWitness) {
        return None;
    }
    let (ir::Expr::ObjectProperty {
        object:
            ir::ObjectRef::Earlier {
                what: ir::EarlierObjects::Selected,
                by: None,
            },
        property,
        information: ir::Information::CurrentOrLastKnown,
    }
    | ir::Expr::Earlier {
        what: ir::EarlierObjects::Revealed,
        measure: ir::ObjectMeasure::Of(property),
        result: None,
        filter: None,
        by: None,
    }) = expr
    else {
        return None;
    };
    Some(super::values::object_property::revealed(
        lowering, scope, expr, property,
    ))
}

/// The power and the toughness of the card that a cost showed can be below
/// zero, as those of the permanent that the other form chooses can.
pub(super) fn witness_may_be_negative(scope: &Scope, expr: &ir::Expr) -> bool {
    scope.payment_input == Some(PaidObject::CastingWitness)
        && matches!(
            expr,
            ir::Expr::Earlier {
                what: ir::EarlierObjects::Revealed,
                measure: ir::ObjectMeasure::Of(ir::Property::Power | ir::Property::Toughness),
                ..
            }
        )
}

fn one(count: &ir::Expr) -> bool {
    matches!(count, ir::Expr::Constant(1))
}

/// The filter of a cost whose one part chooses one object of one zone.
fn chosen_in<'a>(cost: &'a ir::Cost, place: &ir::EventZone) -> Option<&'a ir::ObjectFilter> {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::AbilityController,
                    objects:
                        ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(zone),
                            kind,
                            filter,
                        },
                    count: ir::Count::AsManyAsCan(count),
                    constraints,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let kind_fits = match place {
        ir::EventZone::Battlefield => matches!(kind, ir::ObjectKind::Permanent),
        ir::EventZone::Exile => matches!(kind, ir::ObjectKind::Card),
        ir::EventZone::Hand
        | ir::EventZone::Graveyard
        | ir::EventZone::Library
        | ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => false,
    };
    (zone == place && kind_fits && one(count) && constraints.is_empty()).then_some(filter)
}

fn creature(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
}

fn yours(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
}

fn chooses_own_creature(cost: &ir::Cost) -> bool {
    matches!(
        chosen_in(cost, &ir::EventZone::Battlefield),
        Some(ir::ObjectFilter::AllOf(parts))
            if matches!(
                parts.as_slice(),
                [kind, ir::ObjectFilter::ControlledBy(players)] if creature(kind) && yours(players)
            )
    )
}

fn chooses_warped_creature(cost: &ir::Cost) -> bool {
    matches!(
        chosen_in(cost, &ir::EventZone::Exile),
        Some(ir::ObjectFilter::AllOf(parts))
            if matches!(
                parts.as_slice(),
                [
                    kind,
                    ir::ObjectFilter::State(ir::ObjectState::Warped),
                    ir::ObjectFilter::OwnedBy(players),
                ] if creature(kind) && yours(players)
            )
    )
}

fn reveals_creature(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Reveal {
            count: ir::Count::Exactly(count),
            filter,
            random: false,
        }] if one(count) && creature(filter)
    )
}
