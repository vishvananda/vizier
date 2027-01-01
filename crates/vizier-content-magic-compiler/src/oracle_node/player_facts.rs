//! Conditions and counts of what a player is or did this turn, and of the
//! commanders they have cast this game.
//!
//! One query answers each fact from committed state in one pass over the
//! records that keep it. Reads after a change require the instruction
//! cursor, so counts include completed effects of this resolution.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    Capability, IntegerComparison, Operation, PlayerFact, QueryKind, Register, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::players;

/// Whether the player has a state this module owns. `None` leaves the state
/// to the caller.
pub(super) fn state(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    state: ir::PlayerState,
) -> Option<Lowered<Register>> {
    let fact = match state {
        ir::PlayerState::Monarch => PlayerFact::Monarch,
        ir::PlayerState::Initiative => PlayerFact::Initiative,
        ir::PlayerState::Descended => PlayerFact::Descents,
        ir::PlayerState::CitysBlessing => PlayerFact::CitysBlessing,
        ir::PlayerState::CompletedDungeon => PlayerFact::CompletedDungeons,
        ir::PlayerState::FullParty => PlayerFact::FullParty,
        ir::PlayerState::InTheirMainPhase => PlayerFact::MainPhase,
        ir::PlayerState::Poisoned => PlayerFact::PoisonCounters,
        ir::PlayerState::BeingAttacked => PlayerFact::BeingAttacked,
        ir::PlayerState::EnduringStory => PlayerFact::EnduringStory,
        ir::PlayerState::CommittedCrime => PlayerFact::CrimesCommitted,
        ir::PlayerState::MaxSpeed => return Some(max_speed(lowering, scope, player, state)),
        ir::PlayerState::StartingPlayer => PlayerFact::StartingPlayer,
        ir::PlayerState::InTheirUpkeep
        | ir::PlayerState::ReceivedAVote
        | ir::PlayerState::HasBoon
        | ir::PlayerState::CouldMulligan
        | ir::PlayerState::WholePoolInDeck
        | ir::PlayerState::PossibleDefender
        | ir::PlayerState::RolledHighest
        | ir::PlayerState::ShuffledThisWay
        | ir::PlayerState::CanDraw
        | ir::PlayerState::HeadChef => return None,
    };
    Some(holds(lowering, scope, player, state, fact))
}

fn holds(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    state: ir::PlayerState,
    fact: PlayerFact,
) -> Lowered<Register> {
    // No instruction of a resolution changes the phase or who started, so the
    // first read of either stays true.
    if !matches!(fact, PlayerFact::MainPhase | PlayerFact::StartingPlayer) && !reads_current(scope)
    {
        return Err(lowering.refuse("PlayerState", &state, NodeCapability::Engine(NO_CURSOR)));
    }
    let player = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let left = read(scope, player, fact);
    let right = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison: IntegerComparison::GreaterThan,
    });
    Ok(out)
}

/// "If it's the first combat phase of the turn", or the first end step
/// (rules 506.1 and 513.1). `None` is another window.
pub(super) fn first_of_turn(scope: &mut Scope, window: ir::TurnWindow) -> Option<Register> {
    let fact = if matches!(window, ir::TurnWindow::FirstCombat) {
        PlayerFact::InFirstCombatPhase
    } else if matches!(window, ir::TurnWindow::FirstEndStep) {
        PlayerFact::InFirstEndStep
    } else {
        return None;
    };
    let player = scope.controller();
    let left = read(scope, player, fact);
    let right = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison: IntegerComparison::GreaterThan,
    });
    Some(out)
}

/// The gap of a body that has no instruction to read at.
pub(super) const NO_CURSOR: &str = "player fact after an effect without an instruction cursor";

/// Whether a read where this instruction stands finds the state at this
/// instruction (rule 608.2c): nothing has changed it yet, or the instruction
/// evaluator runs the body (`choice_prefix::reads_fact_after_change`).
pub(super) fn reads_current(scope: &Scope) -> bool {
    scope.emitter.reading_initial_state()
        || matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
}

/// The number of players who have lost the game (rule 104.3). The fact is the
/// game's, so any player reads it.
pub(super) fn players_who_lost(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    if !reads_current(scope) {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Engine(NO_CURSOR)));
    }
    let player = scope.controller();
    Ok(read(scope, player, PlayerFact::PlayersWhoLost))
}

/// Whether it is night (rule 731.1). The fact is the game's, so any player
/// reads it.
pub(super) fn night(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Lowered<Register> {
    if !reads_current(scope) {
        return Err(lowering.refuse("Condition", condition, NodeCapability::Engine(NO_CURSOR)));
    }
    let player = scope.controller();
    let left = read(scope, player, PlayerFact::Night);
    let right = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison: IntegerComparison::GreaterThan,
    });
    Ok(out)
}

/// Speed 4 is max speed (rule 702.179e).
fn max_speed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    state: ir::PlayerState,
) -> Lowered<Register> {
    if !reads_current(scope) {
        return Err(lowering.refuse("PlayerState", &state, NodeCapability::Engine(NO_CURSOR)));
    }
    let player = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let speed = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: speed,
        kind: QueryKind::PlayerSpeed,
        inputs: vec![player],
    });
    let maximum = scope.emitter.constant(4);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: speed,
        right: maximum,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    Ok(out)
}

/// One fact of one player that counts part of a history.
type Fact<'a> = (PlayerFact, &'a ir::PlayerSet);

/// The facts whose sum is this history. A filter the history cannot test has
/// none. Alternative events are summed only when each is a different act, so
/// none is counted twice.
fn history<'a>(
    event: &'a ir::EventSpec,
    measure: &ir::HistoryMeasure,
    window: &ir::HistoryWindow,
) -> Option<Vec<Fact<'a>>> {
    match window {
        ir::HistoryWindow::ThisGame => {
            let commander = matches!(measure, ir::HistoryMeasure::Occurrences)
                .then(|| commander_casts(event))
                .flatten();
            return commander
                .or_else(|| this_game(event, measure))
                .map(|fact| vec![fact]);
        }
        ir::HistoryWindow::ThisTurn => {}
        ir::HistoryWindow::LastTurn => return last_turn(event, measure).map(|fact| vec![fact]),
        ir::HistoryWindow::ThisCombat
        | ir::HistoryWindow::SinceLastTurnOf(_)
        | ir::HistoryWindow::LastTurnOf(_) => return None,
    }
    if let ir::EventSpec::Caused {
        cause,
        event: inner,
    } = event
    {
        return lost_to_opponent(cause, inner, measure).map(|fact| vec![fact]);
    }
    if let Some(fact) = counters_put(event, measure) {
        return Some(vec![fact]);
    }
    if let Some(fact) = excess_damaged(event, measure) {
        return Some(vec![fact]);
    }
    if let ir::EventSpec::Damage(damage) = event {
        return super::damage_taken_facts::facts(damage, measure);
    }
    let ir::EventSpec::AnyOf(events) = event else {
        return this_turn(event, measure).map(|fact| vec![fact]);
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    let first = this_turn(first, measure)?;
    let second = this_turn(second, measure)?;
    let looks = |fact| matches!(fact, PlayerFact::Scries | PlayerFact::Surveils);
    (looks(first.0) && looks(second.0) && first.0 != second.0).then(|| vec![first, second])
}

/// "Was destroyed this turn by a spell or ability an opponent controlled", and
/// the same for a creature spell that was countered. The engine marks these
/// two facts only, each for the player who lost the object.
fn lost_to_opponent<'a>(
    cause: &ir::ObjectFilter,
    event: &'a ir::EventSpec,
    measure: &ir::HistoryMeasure,
) -> Option<Fact<'a>> {
    use ir::ObjectFilter as F;
    let opponents = matches!(
        cause,
        F::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
    );
    let ir::EventSpec::Object {
        event: act,
        objects: F::AllOf(parts),
    } = event
    else {
        return None;
    };
    if !opponents || !matches!(measure, ir::HistoryMeasure::Occurrences) {
        return None;
    }
    if matches!(act, ir::ObjectEvent::Destroyed)
        && let [F::Not(excluded), F::ControlledBy(players)] = parts.as_slice()
        && matches!(excluded.as_ref(), F::CardType(CardType::Creature))
    {
        return Some((PlayerFact::NoncreaturesDestroyedByOpponents, players));
    }
    if matches!(act, ir::ObjectEvent::Countered)
        && let [
            F::CardType(CardType::Creature),
            F::Cast {
                by: Some(by),
                from: None,
            },
        ] = parts.as_slice()
    {
        return Some((PlayerFact::CreatureSpellsCounteredByOpponents, by));
    }
    None
}

/// "If you put a counter on a creature this turn". The history keeps one
/// total for each player and no object, so the kind of counter, who put it
/// and which permanents count select one of the totals.
fn counters_put<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    if !matches!(measure, ir::HistoryMeasure::TotalAmount) {
        return None;
    }
    let event = if let ir::EventSpec::Batch {
        event,
        per: _,
        count: None,
        including: None,
    } = event
    {
        event.as_ref()
    } else {
        event
    };
    let ir::EventSpec::Counters {
        change: ir::CounterChange::Put,
        kind,
        objects,
        by,
    } = event
    else {
        return None;
    };
    let plus = match kind {
        None => false,
        Some(oracle_ir::counter::CounterKind::PowerToughness(1, 1)) => true,
        Some(_) => return None,
    };
    if let Some(by) = by {
        if is_creatures(objects) {
            let fact = if plus {
                PlayerFact::PlusCountersOnCreatures
            } else {
                PlayerFact::CountersOnCreatures
            };
            return Some((fact, by));
        }
        let ir::ObjectFilter::AllOf(parts) = objects else {
            return None;
        };
        let [first, second] = parts.as_slice() else {
            return None;
        };
        let own =
            is_creatures(first) && is_yours(second) || is_yours(first) && is_creatures(second);
        return (plus && own && is_you(by))
            .then_some((PlayerFact::PlusCountersOnYourCreatures, by));
    }
    let ir::ObjectFilter::ControlledBy(controller) = objects else {
        return None;
    };
    plus.then_some((PlayerFact::PlusCountersOnYourPermanents, controller))
}

fn is_creatures(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
    )
}

fn is_you(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
}

fn is_yours(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::ControlledBy(players) if is_you(players))
}

/// "If you've activated a loyalty ability this turn".
fn loyalty<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    let ir::EventSpec::Activated {
        players,
        abilities: ir::ObjectFilter::OnStack(ir::StackTrait::Loyalty),
    } = event
    else {
        return None;
    };
    matches!(measure, ir::HistoryMeasure::Occurrences)
        .then_some((PlayerFact::LoyaltyActivations, players))
}

/// "If you lost life last turn": the history keeps the losses of the turn
/// before, and no other act of it.
fn last_turn<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::Draws,
        players,
        objects: None,
    } = event
    {
        return matches!(measure, ir::HistoryMeasure::Occurrences)
            .then_some((PlayerFact::CardsDrawnLastTurn, players));
    }
    let ir::EventSpec::Player {
        event: ir::PlayerEvent::LosesLife,
        players,
        objects: None,
    } = event
    else {
        return None;
    };
    if matches!(measure, ir::HistoryMeasure::TotalAmount) {
        return Some((PlayerFact::LifeLostLastTurn, players));
    }
    matches!(measure, ir::HistoryMeasure::Occurrences)
        .then_some((PlayerFact::LifeLossEventsLastTurn, players))
}

/// The totals of the whole game: every spell cast and the life gained. A
/// total counts no filtered spell and no separate gain.
fn this_game<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::Any,
    } = event
    {
        return matches!(measure, ir::HistoryMeasure::Occurrences)
            .then_some((PlayerFact::SpellsCastThisGame, players));
    }
    let ir::EventSpec::Player {
        event: ir::PlayerEvent::GainsLife,
        players,
        objects: None,
    } = event
    else {
        return None;
    };
    matches!(measure, ir::HistoryMeasure::TotalAmount)
        .then_some((PlayerFact::LifeGainedThisGame, players))
}

/// "Each time you've cast your commander from the command zone this game".
/// Only its owner can cast a commander from there (rule 903.8), so "a
/// commander" and "your commander" name the same casts.
fn commander_casts(event: &ir::EventSpec) -> Option<Fact<'_>> {
    let ir::EventSpec::Filtered { event, condition } = event else {
        return None;
    };
    if !matches!(
        condition,
        ir::Condition::WasCastFrom {
            object: ir::ObjectRef::EventSubject,
            zone: ir::EventZone::Command,
        }
    ) {
        return None;
    }
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::State(ir::ObjectState::Commander),
    } = event.as_ref()
    else {
        return None;
    };
    Some((PlayerFact::CommanderCasts, players))
}

fn this_turn<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    if let Some(fact) = face_events(event, measure).or_else(|| loyalty(event, measure)) {
        return Some(fact);
    }
    if let ir::EventSpec::Discard {
        players,
        cards: ir::ObjectFilter::Any,
        source_only: false,
        kind: ir::DiscardKind::Any,
        grouping: ir::DiscardGrouping::Card,
    } = event
        && matches!(measure, ir::HistoryMeasure::Occurrences)
    {
        return Some((PlayerFact::CardsDiscarded, players));
    }
    if let Some(fact) = cycled_or_explored(event, measure) {
        return Some(fact);
    }
    let ir::EventSpec::Player {
        event,
        players,
        objects,
    } = event
    else {
        return None;
    };
    if matches!(event, ir::PlayerEvent::LosesLife) && objects.is_none() {
        if matches!(measure, ir::HistoryMeasure::TotalAmount) {
            return Some((PlayerFact::LifeLost, players));
        }
        if matches!(measure, ir::HistoryMeasure::Occurrences) {
            return Some((PlayerFact::LifeLossEvents, players));
        }
        return None;
    }
    if !matches!(measure, ir::HistoryMeasure::Occurrences)
        || !matches!(objects, None | Some(ir::ObjectFilter::Any))
    {
        return None;
    }
    if matches!(event, ir::PlayerEvent::FacesDilemma) {
        return Some((PlayerFact::DilemmasFaced, players));
    }
    if matches!(event, ir::PlayerEvent::PlaysLand) {
        return Some((PlayerFact::LandsPlayed, players));
    }
    if matches!(event, ir::PlayerEvent::Scries) {
        return Some((PlayerFact::Scries, players));
    }
    if matches!(event, ir::PlayerEvent::SearchesLibrary) {
        return Some((PlayerFact::LibrarySearches, players));
    }
    matches!(event, ir::PlayerEvent::Surveils).then_some((PlayerFact::Surveils, players))
}

/// The records preserve only the actor or entry controller, never a card
/// identity or later properties of the permanent (rules 400.7 and 708).
fn face_events<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    use ir::ObjectFilter as F;

    if !matches!(measure, ir::HistoryMeasure::Occurrences) {
        return None;
    }
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::TurnsFaceUp,
        players,
        objects: Some(objects),
    } = event
        && super::search_quality::all_permanent_types(objects)
    {
        return Some((PlayerFact::PermanentsTurnedFaceUp, players));
    }
    let ir::EventSpec::ZoneChange {
        from: None,
        to: ir::EventZone::Battlefield,
        objects: F::AllOf(parts),
    } = event
    else {
        return None;
    };
    let ([
        F::State(ir::ObjectState::FaceDown),
        F::ControlledBy(players),
    ]
    | [
        F::ControlledBy(players),
        F::State(ir::ObjectState::FaceDown),
    ]) = parts.as_slice()
    else {
        return None;
    };
    Some((PlayerFact::FaceDownEntries, players))
}

/// "A creature or planeswalker an opponent controlled was dealt excess
/// damage this turn" (rule 120.10). The record counts for the controller.
fn excess_damaged<'a>(event: &'a ir::EventSpec, measure: &ir::HistoryMeasure) -> Option<Fact<'a>> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::EventSpec::Damage(ir::DamageEvent {
        kind: ir::DamageKind::Excess,
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::AllOf(filters)),
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: _,
    }) = event
    else {
        return None;
    };
    let [first, second] = filters.as_slice() else {
        return None;
    };
    let ((ir::ObjectFilter::AnyOf(types), ir::ObjectFilter::ControlledBy(players))
    | (ir::ObjectFilter::ControlledBy(players), ir::ObjectFilter::AnyOf(types))) = (first, second)
    else {
        return None;
    };
    let creature = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
    };
    let planeswalker = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::CardType(CardType::Planeswalker))
    };
    (matches!(measure, ir::HistoryMeasure::Occurrences)
        && types.len() == 2
        && types.iter().any(creature)
        && types.iter().any(planeswalker))
    .then_some((PlayerFact::ExcessDamagedPermanents, players))
}

/// "If you cycled two or more cards this turn" and "if a permanent you
/// controlled explored this turn". An explore is kept for the controller of
/// the permanent, and no other quality of it.
fn cycled_or_explored<'a>(
    event: &'a ir::EventSpec,
    measure: &ir::HistoryMeasure,
) -> Option<Fact<'a>> {
    if !matches!(measure, ir::HistoryMeasure::Occurrences) {
        return None;
    }
    if let ir::EventSpec::Discard {
        players,
        cards: ir::ObjectFilter::Any,
        source_only: false,
        kind: ir::DiscardKind::Cycling,
        grouping: ir::DiscardGrouping::Card,
    } = event
    {
        return Some((PlayerFact::CardsCycled, players));
    }
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::Explores,
        objects: ir::ObjectFilter::ControlledBy(players),
    } = event
    else {
        return None;
    };
    Some((PlayerFact::Explorations, players))
}

/// Whether `count` owns this history.
pub(super) fn counts(
    event: &ir::EventSpec,
    measure: &ir::HistoryMeasure,
    window: &ir::HistoryWindow,
) -> bool {
    history(event, measure, window).is_some()
}

/// The count of this history for one player.
pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
    measure: &ir::HistoryMeasure,
    window: &ir::HistoryWindow,
) -> Lowered<Register> {
    let Some(facts) = history(event, measure, window) else {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Engine("record of this event")));
    };
    let acting = scope.acting_history
        && facts
            .iter()
            .all(|(_, players)| matches!(players, ir::PlayerSet::One(ir::PlayerRef::Acting)));
    if !reads_current(scope) && !acting {
        return Err(lowering.refuse("Expr", expr, NodeCapability::Engine(NO_CURSOR)));
    }
    let mut total = None;
    for (fact, players) in facts {
        // A total over several players adds the total of each one (rule
        // 119.3). A condition on any one of them is another node.
        // The excess record counts permanents, which add over players, and
        // each damage event has one recipient, so the events add too.
        let several = (matches!(measure, ir::HistoryMeasure::TotalAmount)
            || matches!(
                fact,
                PlayerFact::ExcessDamagedPermanents
                    | PlayerFact::FaceDownEntries
                    | PlayerFact::PermanentsTurnedFaceUp
                    | PlayerFact::CombatDamageEvents
                    | PlayerFact::NoncombatDamageEvents
            ))
            && matches!(players, ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(_));
        let part = lowering.field("event", |lowering| {
            if several {
                super::player_count::facts(lowering, scope, players, fact)
            } else {
                players::lower_single_player(lowering, scope, players)
                    .map(|player| read(scope, player, fact))
            }
        })?;
        total = Some(match total {
            None => part,
            Some(left) => {
                let out = scope.emitter.register(ValueType::Int);
                scope.emitter.push(Operation::CheckedAdd {
                    out,
                    left,
                    right: part,
                });
                out
            }
        });
    }
    total.ok_or_else(|| {
        lowering.refuse("Expr", expr, NodeCapability::Engine("record of this event"))
    })
}

/// The acts of one player that no event of the node states: a card played
/// from exile and combat damage since that player's last turn. Each is one
/// tally of the history.
pub(super) fn tallied_act(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::PlayerDid {
        player,
        event,
        window,
    } = condition
    else {
        return None;
    };
    if let Some(holds) = last_turn_attack(lowering, scope, player, event, window) {
        return Some(holds);
    }
    if let ir::PlayerHistory::AttackedBy(objects) = event
        && matches!(window, ir::ObjectWindow::ThisTurn)
    {
        let player = lowering.field("player", |lowering| {
            super::players::lower_player(lowering, scope, player)
        });
        return Some(player.and_then(|player| {
            lowering.field("event", |lowering| {
                super::filtered_history::combat_attacks::attacked_by(
                    lowering, scope, objects, player,
                )
            })
        }));
    }
    let fact = if let Some(fact) = act_of_this_turn(event, window) {
        fact
    } else if let ir::PlayerHistory::PlayedFromExile(cards) = event
        && matches!(cards.as_ref(), ir::ObjectFilter::Any)
        && matches!(window, ir::ObjectWindow::ThisTurn)
    {
        PlayerFact::CardsPlayedFromExile
    } else if matches!(event, ir::PlayerHistory::WasDealtCombatDamage)
        && matches!(player, ir::PlayerRef::AbilityController)
        && matches!(
            window,
            ir::ObjectWindow::SinceLastTurnOf(ir::PlayerRef::AbilityController)
        )
    {
        PlayerFact::CombatDamagedSinceTheirTurn
    } else {
        return None;
    };
    let lowered = lowering.field("player", |lowering| {
        super::players::lower_player(lowering, scope, player)
    });
    Some(lowered.map(|player| {
        let counted = read(scope, player, fact);
        let one = scope.emitter.constant(1);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: counted,
            right: one,
            comparison: IntegerComparison::GreaterThanOrEqual,
        });
        out
    }))
}

/// An act of this turn that names nothing else.
fn act_of_this_turn(event: &ir::PlayerHistory, window: &ir::ObjectWindow) -> Option<PlayerFact> {
    if !matches!(window, ir::ObjectWindow::ThisTurn) {
        return None;
    }
    if matches!(event, ir::PlayerHistory::PlayedLandNotFromHand) {
        return Some(PlayerFact::LandsPlayedOutsideHand);
    }
    if matches!(event, ir::PlayerHistory::ActivatedGraveyardAbility) {
        return Some(PlayerFact::GraveyardAbilityActivations);
    }
    // Only the result 6 has a record.
    if matches!(
        event,
        ir::PlayerHistory::RolledDie(ir::Comparison::Equal, ir::Expr::Constant(6))
    ) {
        return Some(PlayerFact::SixesRolled);
    }
    matches!(event, ir::PlayerHistory::ActivatedExhaust).then_some(PlayerFact::ExhaustActivations)
}

/// "That player attacked you during their last turn" (rule 508.1).
fn last_turn_attack(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    event: &ir::PlayerHistory,
    window: &ir::ObjectWindow,
) -> Option<Lowered<Register>> {
    let (ir::PlayerHistory::AttackedPlayer(defender), ir::ObjectWindow::LastTurnOf(whose)) =
        (event, window)
    else {
        return None;
    };
    // The record is the attacker's own last turn.
    if format!("{whose:?}") != format!("{player:?}") {
        return None;
    }
    let attacker = lowering.field("player", |lowering| {
        super::players::lower_player(lowering, scope, player)
    });
    Some(attacker.and_then(|attacker| {
        let defender = lowering.field("event", |lowering| {
            super::players::lower_player(lowering, scope, defender)
        })?;
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::PlayerAttackedPlayerLastTurn,
            inputs: vec![attacker, defender],
        });
        Ok(out)
    }))
}

pub(in crate::oracle_node) fn read(
    scope: &mut Scope,
    player: Register,
    fact: PlayerFact,
) -> Register {
    let selector = scope.emitter.constant(i64::from(fact.tag()));
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerFact,
        inputs: vec![player, selector],
    });
    out
}

#[cfg(test)]
#[path = "face_event_history_tests.rs"]
mod face_event_history_tests;
