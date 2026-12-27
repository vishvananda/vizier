//! "You may exile two cards from your graveyard. If you do, ...", or
//! "sacrifice it unless you exile a card from your graveyard": an optional
//! payment that moves a fixed number of cards, which the payer
//! chooses as the ability resolves (rules 608.2d and 118.12). One form names
//! the zone, whose cards, the predicate, the count and the destination.
//!
//! The effect's targets are announced when the ability is put on the stack,
//! before the payment (rule 603.3d). The effect cannot read the paid cards:
//! no binding records them.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::TargetObjectDomain;
use vizier_rules::ObjectPredicate;

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::{Payment, payment_effect};
use super::{objects, targets};
use crate::ability_spec::SelectionPredicateSpec;
use crate::{AbilityZone, TargetOwnerRelation, TargetSpecPredicate};

/// The player chooses the paid cards on resolution, after the effect's
/// targets are announced (rule 603.3d). The frame admits any such target.
pub(super) fn admits_targets(payment: &crate::ResolutionPaymentSpec) -> bool {
    matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::MoveSelectedCards { .. }
    )
}

/// The operands of a supported card movement.
struct Cards<'a> {
    zone: AbilityZone,
    owner: TargetOwnerRelation,
    /// `None` when the printed cost moves any card.
    filter: Option<&'a ir::ObjectFilter>,
    count: u16,
    destination: AbilityZone,
}

/// `None` when the cost or the ability is not one that this payment stage can
/// resume. The general owner of payments then reads it.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    let [part] = pair.cost.parts.as_slice() else {
        return None;
    };
    let cards = cards(part)?;
    // "If you do" or "unless": no mandatory payment and no second branch.
    if scope.resolution != Resolution::Triggered
        || !matches!(pair.player, ir::PlayerRef::AbilityController)
        || !pair.optional
        || !pair.otherwise.instructions.is_empty()
        || scope.payment.is_some()
        || scope.number_choice.is_some()
    {
        return None;
    }
    Some(offer(lowering, scope, operation, pair, &cards))
}

fn cards(part: &ir::CostPart) -> Option<Cards<'_>> {
    if let ir::CostPart::Move {
        selections,
        destination,
    } = part
    {
        return own_cards(selections, destination);
    }
    if let ir::CostPart::ExiledToGraveyard(set) = part {
        return exiled_cards(set, 1);
    }
    if let ir::CostPart::Repeated { part, times } = part
        && let ir::CostPart::ExiledToGraveyard(set) = part.as_ref()
    {
        return exiled_cards(set, fixed_count(times)?);
    }
    None
}

/// Cards from the payer's graveyard or hand, exiled face up, or from the
/// graveyard into the hand or onto the bottom of the library.
fn own_cards<'a>(
    selections: &'a [ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<Cards<'a>> {
    let [selection] = selections else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players { zone, players },
        kind: ir::ObjectKind::Card,
        filter,
    } = &selection.objects
    else {
        return None;
    };
    let zone = if matches!(zone, ir::EventZone::Graveyard) {
        AbilityZone::Graveyard
    } else if matches!(zone, ir::EventZone::Hand) {
        AbilityZone::Hand
    } else {
        return None;
    };
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return None;
    }
    let Some(ir::Count::Exactly(count)) = &selection.choose else {
        return None;
    };
    let count = fixed_count(count)?;
    let destination = paid_destination(destination, zone, count)?;
    Some(Cards {
        zone,
        owner: TargetOwnerRelation::SourceController,
        filter: Some(filter),
        count,
        destination,
    })
}

/// Where the paid cards go. [`AbilityZone::Library`] is the bottom of the
/// owner's library, where the owner would order several cards (rule 401.4),
/// so it admits one card.
fn paid_destination(
    destination: &ir::MovementDestination,
    zone: AbilityZone,
    count: u16,
) -> Option<AbilityZone> {
    let plain =
        |arrival: &ir::CardArrival| arrival.counters.is_empty() && arrival.states.is_empty();
    match destination {
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => Some(AbilityZone::Exile),
        ir::MovementDestination::OwnersHand(arrival)
        | ir::MovementDestination::Hand {
            player: ir::PlayerRef::AbilityController,
            arrival,
        } if zone == AbilityZone::Graveyard && plain(arrival) => Some(AbilityZone::Hand),
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Bottom,
            order: _,
            arrival,
        } if zone == AbilityZone::Graveyard && count == 1 && plain(arrival) => {
            Some(AbilityZone::Library)
        }
        ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersHand(..)
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::OwnersGraveyard(..)
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => None,
    }
}

/// "Put a card an opponent owns from exile into that player's graveyard."
fn exiled_cards(set: &ir::ObjectSet, count: u16) -> Option<Cards<'_>> {
    let opponents = matches!(
        set,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::OwnedBy(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController
            )),
        }
    );
    if !opponents {
        return None;
    }
    Some(Cards {
        zone: AbilityZone::Exile,
        owner: TargetOwnerRelation::OpponentOfSourceController,
        filter: None,
        count,
        destination: AbilityZone::Graveyard,
    })
}

fn fixed_count(count: &ir::Expr) -> Option<u16> {
    let ir::Expr::Constant(value) = count else {
        return None;
    };
    u16::try_from(*value)
        .ok()
        .filter(|value| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(value))
}

/// The shared predicate of the paid cards. Only characteristics a card has
/// in these zones are admitted.
fn predicate(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<SelectionPredicateSpec>> {
    let lowered = lowering.field("filter", |lowering| {
        objects::graveyard_filter(lowering, &mut Scope::default(), filter)
    })?;
    let Some(predicate) = &lowered.predicate else {
        return Ok(None);
    };
    // No consumer binds a name identity or another object for a payment
    // selection.
    let mut named = false;
    predicate.visit(&mut |atom| {
        named |= matches!(
            atom,
            ObjectPredicate::CardName(_)
                | ObjectPredicate::CountsAsNamed(_)
                | ObjectPredicate::Shares { .. }
        );
    });
    if !named
        && let Some((
            _,
            TargetSpecPredicate::ObjectMatching {
                predicate, inputs, ..
            },
        )) = targets::matching(TargetObjectDomain::Permanent, lowered)
    {
        return Ok(Some(SelectionPredicateSpec { predicate, inputs }));
    }
    Err(lowering.refuse(
        "ObjectFilter",
        filter,
        NodeCapability::Slot("card payment filter"),
    ))
}

fn offer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    pair: &Payment<'_>,
    cards: &Cards<'_>,
) -> Lowered<()> {
    let object = match cards.filter {
        Some(filter) => predicate(lowering, filter)?,
        None => None,
    };
    payment_effect(lowering, scope, operation, pair.then, false, false)?;
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::MoveSelectedCards {
            zone: cards.zone,
            owner: cards.owner,
            object,
            count: cards.count,
            destination: cards.destination,
        },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: if pair.negated {
            crate::ResolutionPaymentOutcome::Declined
        } else {
            crate::ResolutionPaymentOutcome::Paid
        },
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}
