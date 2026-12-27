//! One number over several players: the greatest, the smallest or the total
//! (rules 107.2 and 608.2h), and the "some player" test that such a number
//! answers.
//!
//! One query answers each. A number of each player visits the bounded ring of
//! players; a number of permanents makes one selection and one pass over it.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_PLAYERS_CAPTURE, IntegerComparison, MAXIMUM_BOUNDED_ITEMS,
    ObjectReduction, Operation, PlayerMeasure, PlayerScope, QueryKind, Register, SelectorKind,
    ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{players, receipt};

/// What is counted for each player.
#[expect(
    clippy::large_enum_variant,
    reason = "one value lives while one count is lowered"
)]
enum Member {
    Measure(PlayerMeasure),
    /// The permanents that the player controls and that match.
    Permanents(ir::ObjectFilter),
}

/// The history keeps these only up to the last commit, so no instruction of
/// this resolution may come before the read.
fn recorded(measure: PlayerMeasure) -> bool {
    match measure {
        PlayerMeasure::LifeLost | PlayerMeasure::DamageTaken | PlayerMeasure::CardsDrawn => true,
        PlayerMeasure::Life
        | PlayerMeasure::HandSize
        | PlayerMeasure::GraveyardSize
        | PlayerMeasure::Speed
        | PlayerMeasure::LibrarySize
        | PlayerMeasure::CardsThatMayBeDiscarded => false,
    }
}

/// "The greatest number of creatures a player controls".
pub(super) fn among(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    set: &ir::PlayerSet,
    number: &ir::PlayerNumber,
    aggregation: &ir::Aggregation,
) -> Lowered<Register> {
    if let Some(chosen) = super::secret_number::aggregate(scope, set, number, aggregation) {
        return Ok(chosen);
    }
    let reduction = match aggregation {
        ir::Aggregation::Sum => ObjectReduction::Sum,
        ir::Aggregation::Maximum => ObjectReduction::Maximum,
        ir::Aggregation::Minimum => ObjectReduction::Minimum,
    };
    let member = match number {
        ir::PlayerNumber::Life => Member::Measure(PlayerMeasure::Life),
        ir::PlayerNumber::CardsInHand => Member::Measure(PlayerMeasure::HandSize),
        ir::PlayerNumber::Speed => Member::Measure(PlayerMeasure::Speed),
        ir::PlayerNumber::CardsDrawnThisTurn => Member::Measure(PlayerMeasure::CardsDrawn),
        ir::PlayerNumber::Permanents(filter) => Member::Permanents((**filter).clone()),
        ir::PlayerNumber::ChosenNumber => {
            return Err(refuse(lowering, expr, "number that a player chose"));
        }
        ir::PlayerNumber::EnergyPaidOrLostThisTurn => {
            return Err(refuse(lowering, expr, "energy paid or lost this turn"));
        }
        ir::PlayerNumber::Energy
        | ir::PlayerNumber::UnspentMana
        | ir::PlayerNumber::UnspentManaOf(_)
        | ir::PlayerNumber::TurnsBegun
        | ir::PlayerNumber::AttractionsVisitedThisTurn
        | ir::PlayerNumber::DescentsThisTurn
        | ir::PlayerNumber::CardsCycledOrDiscardedThisTurn
        | ir::PlayerNumber::DungeonsCompleted
        | ir::PlayerNumber::CommanderColorIdentity
        | ir::PlayerNumber::RingTemptations
        | ir::PlayerNumber::StartingDeckSize
        | ir::PlayerNumber::DistanceFromHome
        | ir::PlayerNumber::YearsPlayedMagic
        | ir::PlayerNumber::HoursSleptLastNight
        | ir::PlayerNumber::SuperHeroMediaConsumedLastMonth => {
            return Err(refuse(
                lowering,
                expr,
                "no number of this fact over several players",
            ));
        }
    };
    let (reference, visited) =
        lowering.field("players", |lowering| visited(lowering, scope, expr, set))?;
    over(lowering, scope, expr, member, reference, visited, reduction)
}

/// The most cards that one player would discard, if the resolving spell or
/// ability made each player discard their hand now.
pub(super) fn greatest_discard(scope: &mut Scope) -> Register {
    let reference = scope.controller();
    let visited = scope.emitter.constant(i64::from(PlayerScope::All.tag()));
    let measure = scope
        .emitter
        .constant(i64::from(PlayerMeasure::CardsThatMayBeDiscarded.tag()));
    let maximum = scope
        .emitter
        .constant(i64::from(ObjectReduction::Maximum.tag()));
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerExtreme,
        inputs: vec![reference, visited, measure, maximum],
    });
    out
}

/// "The number of poison counters your opponents have": the counters of one
/// kind, over several players.
pub(super) fn counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    set: &ir::PlayerSet,
    counter: i64,
) -> Lowered<Register> {
    let (reference, visited) =
        lowering.field("recipients", |lowering| visited(lowering, scope, expr, set))?;
    let visited = scope.emitter.constant(i64::from(visited.tag()));
    let counter = scope.emitter.constant(counter);
    let reduction = scope
        .emitter
        .constant(i64::from(ObjectReduction::Sum.tag()));
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerCounterExtreme,
        inputs: vec![reference, visited, counter, reduction],
    });
    Ok(out)
}

fn refuse(lowering: &mut Lowering, expr: &ir::Expr, gap: &'static str) -> super::context::Refused {
    lowering.refuse("Expr", expr, NodeCapability::Engine(gap))
}

fn visited(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    set: &ir::PlayerSet,
) -> Lowered<(Register, PlayerScope)> {
    let (reference, visited) = match set {
        ir::PlayerSet::All => return Ok((scope.controller(), PlayerScope::All)),
        ir::PlayerSet::OpponentsOf(player) => (player, PlayerScope::Opponents),
        ir::PlayerSet::OthersThan(player) => (player, PlayerScope::Others),
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(_)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(_)
        | ir::PlayerSet::Union(_)
        | ir::PlayerSet::One(_)
        | ir::PlayerSet::Targets(_)
        | ir::PlayerSet::DamagedBy(_)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(_)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(_)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
            return Err(refuse(
                lowering,
                expr,
                "no number over a filtered set of players",
            ));
        }
    };
    let reference = players::lower_player(lowering, scope, reference)?;
    Ok((reference, visited))
}

fn over(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    member: Member,
    reference: Register,
    visited: PlayerScope,
    reduction: ObjectReduction,
) -> Lowered<Register> {
    let (kind, mut inputs) = match member {
        Member::Measure(measure) => {
            if recorded(measure) && !super::player_facts::reads_current(scope) {
                return Err(lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Engine(super::player_facts::NO_CURSOR),
                ));
            }
            let visited = scope.emitter.constant(i64::from(visited.tag()));
            let measure = scope.emitter.constant(i64::from(measure.tag()));
            (QueryKind::PlayerExtreme, vec![reference, visited, measure])
        }
        Member::Permanents(filter) => {
            let objects = permanents(lowering, scope, filter)?;
            let visited = scope.emitter.constant(i64::from(visited.tag()));
            (
                QueryKind::PlayerGroupExtreme,
                vec![objects, reference, visited],
            )
        }
    };
    inputs.push(scope.emitter.constant(i64::from(reduction.tag())));
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query { out, kind, inputs });
    Ok(out)
}

/// "The player who has the most cards in hand" or "who controls the most
/// creatures": at most one player, and none while two players tie for the
/// greatest number. One pass over the players gathers those with that number,
/// and a second keeps them only when they are one. `None` leaves another
/// reference to the caller.
pub(super) fn leader(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Option<Lowered<Register>> {
    let ir::PlayerRef::Extreme {
        players: set,
        number,
        highest: true,
    } = player
    else {
        return None;
    };
    if !matches!(set.as_ref(), ir::PlayerSet::All) {
        return None;
    }
    let member = match number {
        ir::PlayerNumber::CardsInHand => Member::Measure(PlayerMeasure::HandSize),
        ir::PlayerNumber::Permanents(filter) => Member::Permanents((**filter).clone()),
        ir::PlayerNumber::Life
        | ir::PlayerNumber::Speed
        | ir::PlayerNumber::Energy
        | ir::PlayerNumber::UnspentMana
        | ir::PlayerNumber::UnspentManaOf(_)
        | ir::PlayerNumber::CardsDrawnThisTurn
        | ir::PlayerNumber::ChosenNumber
        | ir::PlayerNumber::TurnsBegun
        | ir::PlayerNumber::AttractionsVisitedThisTurn
        | ir::PlayerNumber::DescentsThisTurn
        | ir::PlayerNumber::CardsCycledOrDiscardedThisTurn
        | ir::PlayerNumber::DungeonsCompleted
        | ir::PlayerNumber::CommanderColorIdentity
        | ir::PlayerNumber::RingTemptations
        | ir::PlayerNumber::StartingDeckSize
        | ir::PlayerNumber::EnergyPaidOrLostThisTurn
        | ir::PlayerNumber::DistanceFromHome
        | ir::PlayerNumber::YearsPlayedMagic
        | ir::PlayerNumber::HoursSleptLastNight
        | ir::PlayerNumber::SuperHeroMediaConsumedLastMonth => return None,
    };
    Some(leading(lowering, scope, player, member))
}

fn leading(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    member: Member,
) -> Lowered<Register> {
    let reference = scope.controller();
    let visited = scope.emitter.constant(i64::from(PlayerScope::All.tag()));
    let maximum = scope
        .emitter
        .constant(i64::from(ObjectReduction::Maximum.tag()));
    let (kind, inputs, counted) = match member {
        Member::Measure(measure) => {
            let measure = scope.emitter.constant(i64::from(measure.tag()));
            (
                QueryKind::PlayerExtreme,
                vec![reference, visited, measure, maximum],
                None,
            )
        }
        Member::Permanents(filter) => {
            let objects = permanents(lowering, scope, filter)?;
            (
                QueryKind::PlayerGroupExtreme,
                vec![objects, reference, visited, maximum],
                Some(objects),
            )
        }
    };
    let greatest = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: greatest,
        kind,
        inputs,
    });
    let order = players::turn_order(scope);
    let tied = gathered_leaders(lowering, scope, player, (order, greatest, counted), None)?;
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::PlayerSetSize,
        inputs: vec![tied],
    });
    let one = scope.emitter.constant(1);
    let alone = compare_int(scope, IntegerComparison::Equal, size, one);
    gathered_leaders(
        lowering,
        scope,
        player,
        (order, greatest, counted),
        Some(alone),
    )
}

/// The players whose number is the greatest, if `guard` holds.
fn gathered_leaders(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    (order, greatest, counted): (Register, Register, Option<Register>),
    guard: Option<Register>,
) -> Lowered<Register> {
    let Some(set) = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    players::each_player_with_order(
        scope,
        players::Visited::gathered(),
        players::Timing::TurnOrder,
        Some(order),
        |scope, item| {
            if let Some(guard) = guard {
                scope.emitter.open_block();
                capture_leader(scope, item, (greatest, counted), set);
                let then_operations = scope.emitter.close_block();
                scope.emitter.push(Operation::If {
                    condition: guard,
                    then_operations,
                    else_operations: Vec::new(),
                });
            } else {
                capture_leader(scope, item, (greatest, counted), set);
            }
        },
    );
    Ok(receipt::load(scope, set, ValueType::PlayerSet))
}

fn capture_leader(
    scope: &mut Scope,
    item: Register,
    (greatest, counted): (Register, Option<Register>),
    set: u16,
) {
    let number = number_of(scope, item, counted);
    let leads = compare_int(scope, IntegerComparison::Equal, number, greatest);
    scope.emitter.open_block();
    scope.emitter.push(Operation::Capture {
        capture_tag: set,
        value: item,
    });
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: leads,
        then_operations,
        else_operations: Vec::new(),
    });
}

/// The cards in the hand of `item`, or the members of `counted` that it
/// controls.
fn number_of(scope: &mut Scope, item: Register, counted: Option<Register>) -> Register {
    let (kind, input) = if let Some(all) = counted {
        let own = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: own,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: vec![all, item],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        (QueryKind::ObjectSetSize, own)
    } else {
        (QueryKind::PlayerHandSize, item)
    };
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out,
        kind,
        inputs: vec![input],
    });
    out
}

fn compare_int(
    scope: &mut Scope,
    comparison: IntegerComparison,
    left: Register,
    right: Register,
) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        comparison,
        left,
        right,
    });
    out
}

fn permanents(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: ir::ObjectFilter,
) -> Lowered<Register> {
    let objects = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    };
    lowering.field("number", |lowering| {
        super::objects::counted_set(lowering, scope, &objects)
    })
}

/// "If an opponent controls more lands than you". Some player's number is
/// greater than a value that does not depend on the player exactly when the
/// greatest such number is, and smaller exactly when the smallest is. `None`
/// leaves another condition to the caller.
pub(super) fn exists(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ExistsPlayer {
        players: set,
        binding,
        condition: inner,
    } = condition
    else {
        return None;
    };
    // The value is lowered outside the player loop, so it must not read an
    // outer binding of the same number.
    if scope
        .loop_player
        .is_some_and(|(outer, _)| outer == binding.0)
    {
        return None;
    }
    let ir::Condition::Compare {
        left,
        test: ir::NumberTest::Compare { comparison, value },
    } = inner.as_ref()
    else {
        return None;
    };
    let (member, presence, other, comparison, right) =
        if let Some((member, presence)) = member(left, binding.0) {
            (member, presence, value, comparison.clone(), false)
        } else {
            let (member, presence) = member(value, binding.0)?;
            (member, presence, left, mirrored(comparison)?, true)
        };
    // A count of events answers only "at least one".
    if presence
        && !matches!(
            (&comparison, other),
            (ir::Comparison::GreaterOrEqual, ir::Expr::Constant(1))
                | (ir::Comparison::Greater, ir::Expr::Constant(0))
        )
    {
        return None;
    }
    let reduction = match &comparison {
        ir::Comparison::Greater | ir::Comparison::GreaterOrEqual => ObjectReduction::Maximum,
        ir::Comparison::Less | ir::Comparison::LessOrEqual => ObjectReduction::Minimum,
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => return None,
    };
    let comparison = super::search_quality::integer_comparison(&comparison)?;
    let side = if right { "left" } else { "value" };
    Some(lowering.field("condition", |lowering| {
        let (reference, visited) =
            lowering.field("players", |lowering| visited(lowering, scope, other, set))?;
        let extreme = over(
            lowering, scope, other, member, reference, visited, reduction,
        )?;
        let bound = lowering.field(side, |lowering| {
            super::values::lower_int(lowering, scope, other)
        })?;
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: extreme,
            right: bound,
            comparison,
        });
        Ok(out)
    }))
}

fn mirrored(comparison: &ir::Comparison) -> Option<ir::Comparison> {
    Some(match comparison {
        ir::Comparison::Greater => ir::Comparison::Less,
        ir::Comparison::GreaterOrEqual => ir::Comparison::LessOrEqual,
        ir::Comparison::Less => ir::Comparison::Greater,
        ir::Comparison::LessOrEqual => ir::Comparison::GreaterOrEqual,
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => return None,
    })
}

/// The number of the bound player that `expr` reads, and whether only its
/// presence is meaningful.
fn member(expr: &ir::Expr, binding: u32) -> Option<(Member, bool)> {
    let bound = |set: &ir::PlayerSet| matches!(set, ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding);
    if let ir::Expr::PlayerNumber {
        player: ir::PlayerRef::Bound(player),
        number,
    } = expr
    {
        if player.0 != binding {
            return None;
        }
        let member = if matches!(number, ir::PlayerNumber::Life) {
            Member::Measure(PlayerMeasure::Life)
        } else if matches!(number, ir::PlayerNumber::CardsInHand) {
            Member::Measure(PlayerMeasure::HandSize)
        } else if matches!(number, ir::PlayerNumber::Speed) {
            Member::Measure(PlayerMeasure::Speed)
        } else if let ir::PlayerNumber::Permanents(filter) = number {
            Member::Permanents((**filter).clone())
        } else {
            return None;
        };
        return Some((member, false));
    }
    if let ir::Expr::CountObjects(objects) = expr {
        let ir::ObjectSet::Zone {
            scope,
            kind,
            filter,
        } = objects.as_ref()
        else {
            return None;
        };
        if let ir::ZoneScope::Players { players, zone } = scope {
            if !bound(players)
                || !matches!(kind, ir::ObjectKind::Card)
                || !matches!(filter, ir::ObjectFilter::Any)
            {
                return None;
            }
            let measure = if matches!(zone, ir::EventZone::Hand) {
                PlayerMeasure::HandSize
            } else if matches!(zone, ir::EventZone::Graveyard) {
                PlayerMeasure::GraveyardSize
            } else if matches!(zone, ir::EventZone::Library) {
                PlayerMeasure::LibrarySize
            } else {
                return None;
            };
            return Some((Member::Measure(measure), false));
        }
        if !matches!(scope, ir::ZoneScope::Shared(ir::EventZone::Battlefield))
            || !matches!(kind, ir::ObjectKind::Permanent)
        {
            return None;
        }
        let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
            parts.as_slice()
        } else {
            std::slice::from_ref(filter)
        };
        let controlled = |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::ControlledBy(set) if bound(set));
        if parts.iter().filter(|part| controlled(part)).count() != 1 {
            return None;
        }
        let mut rest = parts
            .iter()
            .filter(|part| !controlled(part))
            .cloned()
            .collect::<Vec<_>>();
        let rest = if rest.len() > 1 {
            ir::ObjectFilter::AllOf(rest)
        } else {
            rest.pop().unwrap_or(ir::ObjectFilter::Any)
        };
        return Some((Member::Permanents(rest), false));
    }
    let ir::Expr::EventHistory {
        event,
        measure,
        window: ir::HistoryWindow::ThisTurn,
    } = expr
    else {
        return None;
    };
    let presence = if matches!(measure, ir::HistoryMeasure::TotalAmount) {
        false
    } else if matches!(measure, ir::HistoryMeasure::Occurrences) {
        true
    } else {
        return None;
    };
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::LosesLife,
        players,
        objects: None,
    } = event.as_ref()
    {
        return bound(players).then_some((Member::Measure(PlayerMeasure::LifeLost), presence));
    }
    let ir::EventSpec::Damage(ir::DamageEvent {
        kind: ir::DamageKind::Any,
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Players(players),
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    bound(players).then_some((Member::Measure(PlayerMeasure::DamageTaken), presence))
}
