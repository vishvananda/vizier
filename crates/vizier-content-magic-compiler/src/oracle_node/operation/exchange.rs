//! Exchanges (rule 701.12): the two sides trade at once or not at all. Life
//! totals use the engine exchange. Two zones of one player select both sets
//! before either moves, so the work is linear in the cards that move.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir::EventZone;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, QueryKind, SelectorKind};

use crate::oracle_node::body::lower_program;
use crate::oracle_node::{flow, values};

use super::{
    ActionKind, Capability, Lowered, Lowering, NodeCapability, Operation, ProposalKind, RegionKind,
    Register, Scope, ValueType, apply, ir, movement, objects, players, propose,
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
        ir::ExchangeKind::Control
            if let (
                ir::Operand::Objects(ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(EventZone::Battlefield),
                    kind,
                    filter,
                }),
                ir::Operand::Player(other),
                Some(until),
            ) = (first.as_ref(), second.as_ref(), until) =>
        {
            return super::exchange_sets::control(
                lowering,
                scope,
                operation,
                (kind, filter),
                other,
                until,
            );
        }
        ir::ExchangeKind::Ante if until.is_none() => {
            return ante(lowering, scope, operation, first, second);
        }
        ir::ExchangeKind::LifeTotals if until.is_none() => {
            return life_totals(lowering, scope, operation, first, second);
        }
        ir::ExchangeKind::Zones(one, other) if until.is_none() => {
            return zones(lowering, scope, operation, (one, first), (other, second));
        }
        ir::ExchangeKind::LifeWithPower if until.is_none() => {
            return life_with_stat(
                lowering,
                scope,
                operation,
                first,
                second,
                &ir::Property::Power,
            );
        }
        ir::ExchangeKind::LifeWithToughness if until.is_none() => {
            let stat = ir::Property::Toughness;
            return life_with_stat(lowering, scope, operation, first, second, &stat);
        }
        ir::ExchangeKind::Ante
        | ir::ExchangeKind::LifeTotals
        | ir::ExchangeKind::Zones(..)
        | ir::ExchangeKind::LifeWithPower
        | ir::ExchangeKind::LifeWithToughness => "an exchange that ends",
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

/// A life total and the power or toughness of the source (rule 701.12g).
/// Both halves happen or neither (rule 701.12a): the source must be on the
/// battlefield and the life total must be able to become the statistic. The
/// statistic then has a base value that other effects and counters change
/// (rule 613.4b). Both old values are read before either half takes effect.
fn life_with_stat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    first: &ir::Operand,
    second: &ir::Operand,
    stat: &ir::Property,
) -> Lowered<()> {
    let (
        ir::Operand::Players(ir::PlayerSet::One(player)),
        ir::Operand::Object(ir::ObjectRef::Source),
    ) = (first, second)
    else {
        return Err(gap(
            lowering,
            operation,
            "exchanging a life total with the statistic of another object",
        ));
    };
    let Some(source) = scope.source_object() else {
        return Err(gap(
            lowering,
            operation,
            "the source as an object in this frame",
        ));
    };
    let life = ir::Expr::PlayerNumber {
        player: player.clone(),
        number: ir::PlayerNumber::Life,
    };
    let value = ir::Expr::ObjectProperty {
        object: ir::ObjectRef::Source,
        property: stat.clone(),
        // The source is on the battlefield where the value is read.
        information: ir::Information::CurrentOrLastKnown,
    };
    let (power, toughness) = if matches!(stat, ir::Property::Power) {
        (Some(life), None)
    } else {
        (None, Some(life))
    };
    let half = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(u32::MAX),
            operation: ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes: vec![ir::Change::SetBasePowerToughness { power, toughness }],
                duration: ir::Duration::Indefinite,
                evaluation: ir::EffectEvaluation::Snapshot,
            },
        }],
    };
    let player = lowering.field("first", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let region = scope.emitter.register(ValueType::Region);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.push(Operation::ResolveRegion {
        out: region,
        kind: RegionKind::Battlefield,
        owner: None,
    });
    let battlefield = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: battlefield,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let present = query_bool(scope, QueryKind::ObjectInSet, vec![source, battlefield]);
    scope.emitter.open_block();
    let total = lowering.field("second", |lowering| {
        values::lower_int(lowering, scope, &value)
    });
    let lowered = total.and_then(|total| {
        let possible = query_bool(scope, QueryKind::PlayerLifeMayBecome, vec![player, total]);
        scope.emitter.open_block();
        // The change of the total is computed before the new base value,
        // which counts in the statistic at once.
        let current = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out: current,
            kind: QueryKind::PlayerLifeTotal,
            inputs: vec![player],
        });
        let change = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtract {
            out: change,
            left: total,
            right: current,
        });
        let lowered = lowering.field("halves", |lowering| lower_program(lowering, scope, &half));
        propose(
            scope,
            ProposalKind::LifeChange,
            Capability::LifeChangeProposal,
            &[player, change],
        );
        let operations = scope.emitter.close_block();
        scope
            .emitter
            .push(flow::conditional(possible, false, operations, Vec::new()));
        lowered
    });
    let operations = scope.emitter.close_block();
    scope
        .emitter
        .push(flow::conditional(present, false, operations, Vec::new()));
    lowered
}

fn query_bool(scope: &mut Scope, kind: QueryKind, inputs: Vec<Register>) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query { out, kind, inputs });
    out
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
