//! "Any player may [pay a cost]. If a player does, ...": each player in turn
//! order from the active player is offered the cost until one pays it (rules
//! 101.4 and 118.12a). One loop makes the offers and gathers the payer. The
//! consequence is an ordinary instruction after the loop, so it runs once.
//!
//! Work: linear in the players. Each visit reads its own candidates once, and
//! no visit after the payment reads any.
use oracle_ir_grammar::model::visit::{Visitor, Walk};

use super::super::Resolution;
use super::super::{
    IntegerComparison, Lowered, Lowering, NodeCapability, Operation, Payment, QueryKind, Register,
    Scope, ValueType, ir,
};
use super::{Unread, branch_on, consequence, offer, outcomes, payment_cost, payment_cost::Terms};
use crate::oracle_node::{paid, players, receipt};
use vizier_rules::GATHERED_PLAYERS_CAPTURE;

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    set: &ir::PlayerSet,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| Err(lowering.refuse("PlayerRef", pair.player, gap));
    if !matches!(
        set,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..) | ir::PlayerSet::OthersThan(..)
    ) {
        return refuse(lowering, NodeCapability::Slot("offer player domain"));
    }
    if !pair.optional {
        return refuse(
            lowering,
            NodeCapability::Slot("mandatory offer in turn order"),
        );
    }
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.loop_player.is_some()
        || scope.willing.is_some()
    {
        return refuse(
            lowering,
            NodeCapability::Engine("an offer in turn order outside a resolution"),
        );
    }
    let Some(payers) = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return refuse(
            lowering,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        );
    };
    let (performed, unpaid) = outcomes(pair);
    if paid::named_by(performed, pair.receipt) {
        return refuse(
            lowering,
            NodeCapability::Binding("what the accepting player paid"),
        );
    }
    if names_event_player(performed) {
        return refuse(lowering, NodeCapability::Binding("the player who paid"));
    }
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, set)
    })?;
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.willing = Some(item);
        let lowered = visit(lowering, scope, pair, (item, payers));
        scope.willing = None;
        lowered
    })?;
    let none = nobody(scope, payers);
    branch_on(
        lowering,
        scope,
        none,
        |lowering, scope| consequence(lowering, scope, "otherwise", unpaid),
        |lowering, scope| consequence(lowering, scope, "then", performed),
    )
}

/// Whether the consequence of a payment names a player of the trigger's
/// event. The grammar binds "that player" there to the event's player and
/// not to the player who paid (rule 608.2c), so no register holds the player
/// that the text means. When the source entered, that event player is the
/// controller of the source.
fn names_event_player(consequence: &ir::Program) -> bool {
    let mut names = EventPlayer(false);
    consequence.walk(&mut names);
    names.0
}

struct EventPlayer(bool);

impl Visitor for EventPlayer {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        let event = |object: &ir::ObjectRef| {
            matches!(object, ir::ObjectRef::EventSubject | ir::ObjectRef::Source)
        };
        self.0 |=
            if let ir::PlayerRef::ControllerOf(object) | ir::PlayerRef::OwnerOf(object) = player {
                event(object)
            } else {
                matches!(
                    player,
                    ir::PlayerRef::EventSubject | ir::PlayerRef::EventOtherPlayer
                )
            };
        !self.0
    }
}

/// Offer the cost to the visited player while nobody has paid it.
fn visit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    (item, set): (Register, u16),
) -> Lowered<()> {
    let open = nobody(scope, set);
    branch_on(
        lowering,
        scope,
        open,
        |lowering, scope| {
            let terms = Terms {
                player: pair.player,
                optional: true,
                partial: false,
            };
            let costs = match payment_cost::read(lowering, scope, terms, pair.cost) {
                Ok(costs) => costs,
                Err(Unread::Cost) => {
                    let gap = crate::oracle_node::cost_gaps::offered(pair.cost);
                    return Err(lowering.refuse("PlayerRef", pair.player, gap));
                }
                Err(Unread::Instruction(operation)) => {
                    return Err(lowering.refuse(
                        "Operation",
                        operation,
                        NodeCapability::Engine("payment possibility of this instruction"),
                    ));
                }
            };
            offer(
                lowering,
                scope,
                pair,
                (&costs, None, false),
                &|_, scope| {
                    scope.emitter.push(Operation::Capture {
                        capture_tag: set,
                        value: item,
                    });
                    Ok(())
                },
                &|_, _| Ok(()),
            )
        },
        |_, _| Ok(()),
    )
}

/// Whether no player has paid yet.
fn nobody(scope: &mut Scope, set: u16) -> Register {
    let gathered = receipt::load(scope, set, ValueType::PlayerSet);
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::PlayerSetSize,
        inputs: vec![gathered],
    });
    let one = scope.emitter.constant(1);
    let none = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: none,
        left: size,
        right: one,
        comparison: IntegerComparison::LessThan,
    });
    none
}
