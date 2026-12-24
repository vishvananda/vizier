#![forbid(clippy::wildcard_enum_match_arm)]
//! A resolving ability can pay by moving a fixed number of chosen cards
//! (rules 608.2d and 118.12). The candidates are read when the ability
//! resolves. With too few of them the payer cannot choose to pay.

use vizier_content_magic::{
    AbilityZone, ResolutionPaymentCost, SelectionPredicateDefinition, TargetOwnerRelation,
};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::ObjectGroupChoiceSpec;
use crate::state::{
    ObjectReference, ObjectRole, StackAbilityState, StackChoices, TargetRef, ZoneChangeRequest,
    ZoneKind,
};

#[derive(Clone, Copy)]
struct CardPayment<'a> {
    player: PlayerId,
    zone: AbilityZone,
    owner: TargetOwnerRelation,
    object: Option<&'a SelectionPredicateDefinition>,
    count: u16,
    destination: AbilityZone,
}

fn payment<'a>(query: RulesQuery<'a>, ability: &StackAbilityState) -> Option<CardPayment<'a>> {
    let payment = query
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let ResolutionPaymentCost::MoveSelectedCards {
        zone,
        owner,
        object,
        count,
        destination,
    } = &payment.cost
    else {
        return None;
    };
    let player = super::triggers::resolution_trigger_player(query, ability, payment.payer)?;
    Some(CardPayment {
        player,
        zone: *zone,
        owner: *owner,
        object: object.as_ref(),
        count: *count,
        destination: *destination,
    })
}

/// Whether the resolving ability on the stack offers a card payment.
pub(super) fn offers(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query
        .resolution_ability(object)
        .is_some_and(|ability| payment(query, &ability).is_some())
}

/// One owner test and at most one predicate test per card in the zone.
fn candidates(
    query: RulesQuery<'_>,
    ability: &StackAbilityState,
    payment: CardPayment<'_>,
) -> Vec<ObjectId> {
    let location = match payment.zone {
        AbilityZone::Graveyard => {
            query.optional_location(ZoneKind::Graveyard, Some(payment.player))
        }
        AbilityZone::Hand => query.optional_location(ZoneKind::Hand, Some(payment.player)),
        AbilityZone::Exile => query.optional_location(ZoneKind::Exile, None),
        AbilityZone::Any
        | AbilityZone::Library
        | AbilityZone::Battlefield
        | AbilityZone::Stack
        | AbilityZone::Command
        | AbilityZone::Ante
        | AbilityZone::Sideboard => None,
    };
    let Some(location) = location else {
        return Vec::new();
    };
    let substitutions =
        super::text_words::ability_substitutions(query, &ability.source, ability.definition);
    let mut candidates = query
        .objects_in(location)
        .iter()
        .copied()
        .filter(|object| {
            let Some(state) = query.object(*object) else {
                return false;
            };
            // A token or a copy outside the battlefield is not a card.
            if !matches!(state.role, ObjectRole::ZoneCard) || state.is_token() {
                return false;
            }
            let owned = query
                .owner(*object)
                .is_some_and(|owner| match payment.owner {
                    TargetOwnerRelation::SourceController => owner == payment.player,
                    TargetOwnerRelation::OpponentOfSourceController => {
                        query.players_are_opponents(payment.player, owner)
                    }
                    TargetOwnerRelation::Any => false,
                });
            owned
                && payment.object.is_none_or(|predicate| {
                    // A face-down card has no characteristics to test.
                    state
                        .representation
                        .card_like()
                        .is_some_and(|card| card.face.face_down.is_none())
                        && super::query::bound_predicate_holds(
                            query,
                            ability.controller,
                            Some(&ability.source),
                            &ObjectReference::Live(*object),
                            (&predicate.predicate, &predicate.inputs),
                            &substitutions,
                        )
                })
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates
}

pub(super) fn current_choice(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let ability = query.resolution_ability(object)?;
    let payment = payment(query, &ability)?;
    query.player(payment.player)?;
    let candidates = candidates(query, &ability, payment);
    let count = u32::from(payment.count);
    let maximum = u32::try_from(candidates.len()).ok()?.min(count);
    Some((
        payment.player,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::CostPayment,
            // A maximum below this declines the payment without a decision.
            minimum: count,
            maximum,
            ordered: false,
            candidates,
        },
    ))
}

/// The moves a payment makes. `None` declines. The paid cards are not
/// recorded as operands of the effect, which cannot read them.
pub(super) fn prepare(
    engine: &MagicEngine,
    object: ObjectId,
    selected: Option<&[ObjectId]>,
) -> Result<(StackChoices, Vec<ZoneChangeRequest>), EngineFault> {
    let Some(selected) = selected else {
        return Ok((StackChoices::default(), Vec::new()));
    };
    let query = engine.rules_query();
    let ability = query
        .resolution_ability(object)
        .ok_or(EngineFault::StackObject)?;
    let payment = payment(query, &ability).ok_or(EngineFault::AbilityDefinition)?;
    let mut selected = selected.to_vec();
    selected.sort_unstable();
    selected.dedup();
    if selected.len() != usize::from(payment.count) {
        return Err(EngineFault::DecisionRouting);
    }
    let mut requests = Vec::new();
    for object in selected {
        let owner = engine.owner(object).ok_or(EngineFault::ZoneChange)?;
        let target = TargetRef::Object(object);
        let destination = match payment.destination {
            AbilityZone::Exile => engine.location(ZoneKind::Exile, None),
            AbilityZone::Graveyard => engine.location(ZoneKind::Graveyard, Some(owner)),
            AbilityZone::Hand => engine.location(ZoneKind::Hand, Some(owner)),
            AbilityZone::Library => engine.location(ZoneKind::Library, Some(owner)),
            AbilityZone::Any
            | AbilityZone::Battlefield
            | AbilityZone::Stack
            | AbilityZone::Command
            | AbilityZone::Ante
            | AbilityZone::Sideboard => return Err(EngineFault::AbilityDefinition),
        };
        // A paid card goes to the bottom of a library.
        let request = if payment.destination == AbilityZone::Library {
            super::zone_move::plan_in_owner_library(
                engine,
                &target,
                destination,
                owner,
                crate::state::LibraryEdge::Bottom,
            )?
        } else {
            super::zone_move::plan(engine, &target, destination, owner)?
        };
        requests.push(request.ok_or(EngineFault::ZoneChange)?);
    }
    Ok((StackChoices::default(), requests))
}
