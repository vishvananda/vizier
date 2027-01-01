//! Owner of the gift of a static play permission: "If you do, it gains ...".
//! The permitted spell or land gets an ability, or a keyword until end of
//! turn (rules 400.7a and 611.2). The quoted ability is linked to the ability
//! that states the permission; the engine gives it as the card is played.
//!
//! Work: one visit of the effects of one permission.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{PLAY_RIDER_LINK_ROLE, PlayGift, with_play_rider};
use vizier_rules::{PlayPermissionCards, PlayZone, Program};

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::group::{self, NodePart, PartRole};

/// The gift that a permission states.
pub(super) enum Rider<'a> {
    Ability(&'a ir::Ability),
    ThisTurn(&'a ir::Keyword),
    /// A linked trigger observes the permission's committed use.
    OnUse(&'a ir::Program),
}

/// Read a trigger of the affected player's use separately from an ability
/// granted to the played spell or land. The event covers both kinds of play.
pub(super) fn on_use<'a>(
    effects: &'a [ir::Operand],
    action: &ir::CardPlayAction,
) -> Option<Rider<'a>> {
    let [ir::Operand::Event(event), ir::Operand::Program(body)] = effects else {
        return None;
    };
    let observed: &ir::EventSpec = event;
    (matches!(action, ir::CardPlayAction::Either)
        && matches!(
            observed,
            ir::EventSpec::Player {
                players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                event: ir::PlayerEvent::PlaysCard,
                objects: None,
            }
        ))
    .then_some(Rider::OnUse(body))
}

/// The gift that the effects of a permission state. `None` for every other
/// effect list, which `play_terms` reads or refuses.
pub(super) fn split(effects: &[ir::Operand]) -> Option<Rider<'_>> {
    let [ir::Operand::List(members)] = effects else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = members.as_slice()
    else {
        return None;
    };
    if family != "SpellEffect" {
        return None;
    }
    match (form.as_str(), operands.as_slice()) {
        ("AddAbility", [ir::Operand::Ability(ability)]) => Some(Rider::Ability(ability)),
        (
            "AddAbilityUntil",
            [
                ir::Operand::Ability(ability),
                ir::Operand::Duration(ir::Duration::EndOfTurn),
            ],
        ) => {
            let ir::Ability::Keyword(keyword) = ability.as_ref() else {
                return None;
            };
            Some(Rider::ThisTurn(keyword))
        }
        _ => None,
    }
}

/// The permission program with its gift, and the part that holds the gifted
/// ability.
pub(super) fn attach(
    lowering: &mut Lowering,
    rule: &ir::PlayerRule,
    rider: &Rider<'_>,
    (cards, zone): (PlayPermissionCards, PlayZone),
    program: Program,
) -> Lowered<(Program, Option<NodePart>)> {
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine(super::play_terms::EFFECT),
        )
    };
    if let Rider::OnUse(body) = rider {
        if zone != PlayZone::Exile || !matches!(cards, PlayPermissionCards::ExiledWith(_)) {
            return Err(refused(lowering));
        }
        let child = super::play_grant_use::static_trigger(lowering, rule, body)?;
        return Ok((program, Some(child)));
    }
    if cards != PlayPermissionCards::ZoneCards
        || !matches!(zone, PlayZone::Graveyard | PlayZone::LibraryTop)
    {
        return Err(refused(lowering));
    }
    let (gift, child) = match rider {
        Rider::OnUse(_) => return Err(refused(lowering)),
        Rider::Ability(ability) => (PlayGift::Ability, Some(child(lowering, ability)?)),
        Rider::ThisTurn(keyword) => {
            let Some(keyword) = super::granted_keyword(keyword) else {
                return Err(refused(lowering));
            };
            (PlayGift::KeywordThisTurn(keyword), None)
        }
    };
    match with_play_rider(program, gift) {
        Some(program) => Ok((program, child)),
        None => Err(refused(lowering)),
    }
}

/// The quoted ability, as an ability that is linked to the permission.
fn child(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodePart> {
    let zones = lowering.zones.take();
    let lowered = lowering.field("effects", |lowering| {
        super::frame::lower_ability(lowering, ability)
    });
    lowering.zones = zones;
    let mut part = match lowered? {
        NodeAbility::Group(mut group) if group.parts.len() == 1 => group.parts.remove(0),
        NodeAbility::Group(_) => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("gifted ability of more than one part"),
            ));
        }
        node @ (NodeAbility::Spell(_)
        | NodeAbility::Activated(_)
        | NodeAbility::Triggered(_)
        | NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Static(_)
        | NodeAbility::Replacement(_)) => group::part(node, PartRole::Printed),
    };
    // The linked ability is not the keyword of a face.
    part.effects.clear();
    part.mechanic_id = None;
    part.syntax_form = None;
    part.role = PartRole::CreatedWatch(PLAY_RIDER_LINK_ROLE);
    Ok(part)
}
