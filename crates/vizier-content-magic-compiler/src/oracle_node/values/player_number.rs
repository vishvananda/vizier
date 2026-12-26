//! One number that a player has now (rules 119, 122.1, 309.7, 402, 700.11 and
//! 702.179).
//!
//! Each number is one engine query or fact for one player. The permanents that
//! a player controls are one count of a set. Work: a constant number of
//! operations, and one pass over the battlefield for a count of permanents.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, CounterKind, PlayerFact, QueryKind, Register};

use super::super::bindings::Scope;
use super::super::context::{Lowered, Lowering, NodeCapability};

/// How the engine answers a number of a player.
enum Read {
    Query(QueryKind),
    Fact(PlayerFact),
    Counters(CounterKind),
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    player: &ir::PlayerRef,
    number: &ir::PlayerNumber,
) -> Lowered<Register> {
    use ir::PlayerNumber as N;
    let read = match number {
        N::Life => Read::Query(QueryKind::PlayerLifeTotal),
        N::Speed => Read::Query(QueryKind::PlayerSpeed),
        N::CardsInHand => Read::Query(QueryKind::PlayerHandSize),
        N::CardsDrawnThisTurn => Read::Query(QueryKind::PlayerCardsDrawnThisTurn),
        // A card that is cycled is discarded (rule 702.29a).
        N::CardsCycledOrDiscardedThisTurn => Read::Fact(PlayerFact::CardsDiscarded),
        N::DescentsThisTurn => Read::Fact(PlayerFact::Descents),
        N::DungeonsCompleted => Read::Fact(PlayerFact::CompletedDungeons),
        N::Energy => Read::Counters(CounterKind::Energy),
        N::Permanents(filter) => return permanents(lowering, scope, player, filter),
        N::UnspentMana => Read::Fact(PlayerFact::UnspentMana),
        N::UnspentManaOf(color) => match unspent(color) {
            Some(fact) => Read::Fact(fact),
            None => return refuse(lowering, expr, "unspent mana of a chosen color"),
        },
        N::ChosenNumber => return refuse(lowering, expr, "number that a player chose"),
        N::TurnsBegun => Read::Fact(PlayerFact::TurnsBegun),
        N::AttractionsVisitedThisTurn => {
            return refuse(lowering, expr, "Attraction visits of a turn");
        }
        N::CommanderColorIdentity => {
            return refuse(lowering, expr, "colors of a commander identity");
        }
        N::RingTemptations => Read::Fact(PlayerFact::RingTemptations),
        N::StartingDeckSize => return refuse(lowering, expr, "starting deck size"),
        N::EnergyPaidOrLostThisTurn => {
            return refuse(lowering, expr, "energy paid or lost this turn");
        }
        N::DistanceFromHome
        | N::YearsPlayedMagic
        | N::HoursSleptLastNight
        | N::SuperHeroMediaConsumedLastMonth => {
            return refuse(lowering, expr, "measurement outside the game");
        }
    };
    // Life and speed keep their earlier moment rule. The other numbers are
    // read where the instruction stands, or before any change (rule 608.2h).
    // A number of turns changes only as a turn begins.
    if !matches!(number, N::Life | N::Speed | N::TurnsBegun)
        && !matches!(read, Read::Counters(_))
        && !crate::oracle_node::player_facts::reads_current(scope)
    {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine(crate::oracle_node::player_facts::NO_CURSOR),
        ));
    }
    if let Read::Counters(kind) = read {
        let holder = ir::Recipients::Players(ir::PlayerSet::One(player.clone()));
        return super::counter_count::lower(lowering, scope, expr, &holder, Some(kind));
    }
    let input = lowering.field("player", |lowering| {
        super::super::players::lower_player(lowering, scope, player)
    })?;
    if let Read::Fact(fact) = read {
        return Ok(super::super::player_facts::read(scope, input, fact));
    }
    let Read::Query(kind) = read else {
        return refuse(lowering, expr, "number of a player");
    };
    scope.emitter.require(Capability::StateQuery);
    Ok(super::query_int(scope, kind, input))
}

fn unspent(color: &ir::ManaColor) -> Option<PlayerFact> {
    Some(match color {
        ir::ManaColor::White => PlayerFact::UnspentWhiteMana,
        ir::ManaColor::Blue => PlayerFact::UnspentBlueMana,
        ir::ManaColor::Black => PlayerFact::UnspentBlackMana,
        ir::ManaColor::Red => PlayerFact::UnspentRedMana,
        ir::ManaColor::Green => PlayerFact::UnspentGreenMana,
        ir::ManaColor::Colorless => PlayerFact::UnspentColorlessMana,
        ir::ManaColor::Chosen => return None,
    })
}

fn refuse(lowering: &mut Lowering, expr: &ir::Expr, gap: &'static str) -> Lowered<Register> {
    Err(lowering.refuse("Expr", expr, NodeCapability::Engine(gap)))
}

/// The permanents that the player controls and that match.
fn permanents(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let controlled = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player.clone()));
    let objects = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(vec![filter.clone(), controlled]),
    };
    lowering.field("number", |lowering| super::count(lowering, scope, &objects))
}
