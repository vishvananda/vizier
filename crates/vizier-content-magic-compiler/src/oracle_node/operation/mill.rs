//! "Mill": the top cards of each library move to their owners' graveyards
//! (rule 701.17).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, RegionKind, Register, SelectorKind,
    ValueType,
};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering};
use super::super::{movement, objects, players, targeted_players, values};

/// The grammar numbers the results that an instruction names from zero, and
/// the others from the top down.
const FIRST_UNNAMED_RESULT: u32 = u32::MAX / 2;

pub(super) fn mill(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, players)
    });
    // Keep the register order for a single library. A group resolves
    // each pair of regions inside the loop after computing the amount.
    let regions = if let Ok(players::Visited::One(player)) = visited {
        Some(mill_regions(scope, player))
    } else {
        None
    };
    let count = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    });
    let (visited, count) = (visited?, count?);
    scope.keyword_actions.insert("Mill");
    // A later instruction can read the milled cards, so the cards of all
    // the players move as one set, each to its owner's graveyard (CR 400.3).
    let opponents = matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) && scope.result.is_some_and(|id| id < FIRST_UNNAMED_RESULT);
    if opponents
        || matches!(players, ir::PlayerSet::All) && scope.result.is_some_and(|id| id != u32::MAX)
    {
        // Only a player who mills is in the set: a rule can ask that player
        // about the number of cards.
        let milling = if opponents {
            targeted_players::gather(lowering, scope, players)?
        } else {
            players::turn_order(scope)
        };
        let cards = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        let mill = scope.emitter.constant(1);
        scope.emitter.push(Operation::Select {
            out: cards,
            selector: SelectorKind::TopLibraryCardsOfPlayers,
            inputs: vec![milling, count, mill],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        let player = scope.controller();
        let graveyard = movement::resolve_region(scope, RegionKind::Graveyard, Some(player));
        return movement::move_batch(
            lowering,
            scope,
            objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS),
            graveyard,
            player,
        );
    }
    if let players::Visited::One(player) = visited {
        let [library, graveyard] = regions.expect("one library");
        let cards = milled_top(scope, library, count, player);
        return movement::move_batch(
            lowering,
            scope,
            objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS),
            graveyard,
            player,
        );
    }
    scope.emitter.require(Capability::ZoneMoveProposal);
    players::each_player(
        scope,
        visited,
        players::Timing::Simultaneous,
        |scope, player| {
            let [library, graveyard] = mill_regions(scope, player);
            let cards = milled_top(scope, library, count, player);
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let card = objects::as_target(scope, item);
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![card, graveyard, player],
            });
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection: cards,
                item,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations,
            });
        },
    );
    Ok(())
}

fn mill_regions(scope: &mut Scope, player: Register) -> [Register; 2] {
    [RegionKind::Library, RegionKind::Graveyard]
        .map(|kind| movement::resolve_region(scope, kind, Some(player)))
}

/// The top cards that `player` mills. The engine asks the rules that replace
/// the number (rule 701.17a), so the selection has no bound of the count.
fn milled_top(scope: &mut Scope, library: Register, count: Register, player: Register) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::TopObjectsInRegion,
        inputs: vec![library, count, player],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    cards
}
