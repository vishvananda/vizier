//! Exchanges (rule 701.12): the two sides trade at once or not at all. Life
//! totals use the engine exchange. Two zones of one player select both sets
//! before either moves, so the work is linear in the cards that move.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir::EventZone;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, SelectorKind};

use super::{
    ActionKind, Capability, Lowered, Lowering, NodeCapability, Operation, ProposalKind, RegionKind,
    Register, Scope, ValueType, apply, ir, movement, objects, players,
};

pub(super) fn exchange(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Exchange {
        kind,
        first,
        second,
        until,
    } = operation
    else {
        unreachable!()
    };
    let missing = match kind {
        ir::ExchangeKind::Ante if until.is_none() => {
            return ante(lowering, scope, operation, first, second);
        }
        ir::ExchangeKind::LifeTotals if until.is_none() => {
            return life_totals(lowering, scope, operation, first, second);
        }
        ir::ExchangeKind::Zones(one, other) if until.is_none() => {
            return zones(lowering, scope, operation, (one, first), (other, second));
        }
        ir::ExchangeKind::Ante | ir::ExchangeKind::LifeTotals | ir::ExchangeKind::Zones(..) => {
            "an exchange that ends"
        }
        // Both halves must be possible, and no action sets a life total and a
        // base power or toughness together.
        ir::ExchangeKind::LifeWithPower | ir::ExchangeKind::LifeWithToughness => {
            "exchanging a life total with a power or toughness"
        }
        // Two permanents use the keyword action. The other forms name a
        // spell or two sets.
        ir::ExchangeKind::Control => "exchanging control of a spell or of sets",
        ir::ExchangeKind::Ownership => "exchanging ownership outside the ante",
        ir::ExchangeKind::TextBoxes => "exchanging text boxes",
        ir::ExchangeKind::Power => "exchanging power",
    };
    Err(gap(lowering, operation, missing))
}

fn gap(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    missing: &'static str,
) -> crate::oracle_node::context::Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(missing))
}

fn life_totals(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    first: &ir::Operand,
    second: &ir::Operand,
) -> Lowered<()> {
    let (ir::Operand::Player(first), ir::Operand::Player(second)) = (first, second) else {
        return Err(gap(
            lowering,
            operation,
            "exchanging the totals of player sets",
        ));
    };
    let first = lowering.field("first", |lowering| {
        players::lower_player(lowering, scope, first)
    })?;
    let second = lowering.field("second", |lowering| {
        players::lower_player(lowering, scope, second)
    })?;
    total_exchange(scope, first, second);
    Ok(())
}

/// The one emission of the life total exchange, for both grammar forms.
pub(in crate::oracle_node) fn total_exchange(scope: &mut Scope, first: Register, second: Register) {
    // No limit on the difference of the two totals.
    let limit = scope.emitter.constant(-1);
    apply(
        scope,
        ActionKind::ExchangeLifeTotals,
        vec![first, second, limit],
        2,
    );
}

/// The region of a zone that each player has one of and that holds cards.
fn card_region(zone: &EventZone) -> Option<RegionKind> {
    match zone {
        EventZone::Graveyard => Some(RegionKind::Graveyard),
        EventZone::Hand => Some(RegionKind::Hand),
        EventZone::Library => Some(RegionKind::Library),
        EventZone::Battlefield
        | EventZone::Exile
        | EventZone::Stack
        | EventZone::Command
        | EventZone::Ante
        | EventZone::Outside
        | EventZone::PlanarDeck => None,
    }
}

fn zones(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (one, first): (&EventZone, &ir::Operand),
    (other, second): (&EventZone, &ir::Operand),
) -> Lowered<()> {
    let controllers = |operand: &ir::Operand| {
        matches!(
            operand,
            ir::Operand::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    if !controllers(first) || !controllers(second) {
        return Err(gap(
            lowering,
            operation,
            "exchanging the zones of other players",
        ));
    }
    let (Some(one), Some(other)) = (card_region(one), card_region(other)) else {
        return Err(gap(lowering, operation, "exchanging this pair of zones"));
    };
    let controller = scope.controller();
    let one = movement::resolve_region(scope, one, Some(controller));
    let other = movement::resolve_region(scope, other, Some(controller));
    let from_one = cards_in(scope, one);
    let from_other = cards_in(scope, other);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.open_block();
    let moved = [(from_one, other), (from_other, one)]
        .into_iter()
        .try_for_each(|(cards, destination)| {
            objects::for_each_selected(
                lowering,
                scope,
                cards,
                MAXIMUM_BOUNDED_ITEMS,
                |_, scope, card| {
                    scope.emitter.push(Operation::ProposeEvent {
                        kind: ProposalKind::ZoneMove,
                        inputs: vec![card, destination, controller],
                    });
                    Ok(())
                },
            )
        });
    let operations = scope.emitter.close_block();
    moved?;
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations,
    });
    Ok(())
}

fn cards_in(scope: &mut Scope, region: Register) -> Register {
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    cards
}

fn ante(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    first: &ir::Operand,
    second: &ir::Operand,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        gap(
            lowering,
            operation,
            "an ante exchange other than a target with your top card",
        )
    };
    let (ir::Operand::Object(object), ir::Operand::Objects(cards)) = (first, second) else {
        return Err(invalid(lowering));
    };
    let ir::ObjectRef::Target { slot, index } = object else {
        return Err(invalid(lowering));
    };
    let Some(target) = scope.bindings.target(slot.0, *index) else {
        return Err(invalid(lowering));
    };
    if !scope.bindings.ante_targets.contains(&target.register) {
        return Err(invalid(lowering));
    }
    let (owner, count) = objects::library_prefix(lowering, cards)?;
    if !matches!(owner, ir::PlayerRef::AbilityController) || count != 1 {
        return Err(invalid(lowering));
    }
    let controller = scope.controller();
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ChangeObjectOwner));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ChangeObjectOwner,
        inputs: vec![target.register, controller],
        continuation_slot: None,
        item_bound: 1,
    });
    let ante = movement::resolve_region(scope, RegionKind::Ante, None);
    let library = movement::resolve_region(scope, RegionKind::Library, Some(controller));
    let one = scope.emitter.constant(1);
    let top = objects::top_cards(scope, library, one, 1);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.open_block();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![target.register, library, controller],
    });
    objects::each_optional(lowering, scope, top, |_, scope, card| {
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![card, ante, controller],
        });
        Ok(())
    })?;
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::Simultaneous {
        maximum: 2,
        operations,
    });
    Ok(())
}
