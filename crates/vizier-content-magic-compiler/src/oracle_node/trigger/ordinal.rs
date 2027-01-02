//! Subscription to an ordinal event in the current turn.
//!
//! A draw and a cast carry their ordinal on the trigger. Another counted act
//! is one reading of the turn history, tested as the event happens. Both
//! counts include the events before the source entered (rule 603.2).

use std::borrow::Cow;

use vizier_content_magic::{EventRole, ObjectAct};
use vizier_rules::{
    Capability, DamageSourceRole, DamagedRole, HistoryEvent, HistoryMoveQuery, HistoryReduction,
    IntegerComparison, ObjectPredicate, Operation, PlayerFact, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

use super::super::bindings::Scope;

use super::{
    Lowered, Lowering, NodeCapability, NodeTrigger, TYPE, TriggerControllerScope, TriggerEventKind,
    TriggerObservationCondition, TriggerSubject, ir, scope_of, spec,
};

/// "Attacks for the first time each turn": the declaration observer knows
/// whether the source attacked before (rule 508.3a).
fn first_attack(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
) -> Lowered<NodeTrigger> {
    let mut trigger = super::lower_event(lowering, counted)?;
    if trigger.spec.event != TriggerEventKind::AttackersDeclared
        || trigger.spec.subject != TriggerSubject::Source
        || trigger.spec.observation_condition.is_some()
        || !trigger.alternatives.is_empty()
    {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("turn history of object events"),
        ));
    }
    trigger.spec.observation_condition = Some(TriggerObservationCondition::FirstAttackThisTurn);
    Ok(trigger)
}

/// "For the first time each turn": the first event of a turn, or the first
/// targeting of each object.
pub(super) fn first_each_turn(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
) -> Lowered<NodeTrigger> {
    // "This creature becomes tapped for the first time": the record of one
    // permanent's taps.
    if let ir::EventSpec::Object {
        event: ir::ObjectEvent::BecomesTapped,
        objects,
    } = counted
        && super::is_source(objects)
    {
        return first_for_object(lowering, event, counted);
    }
    if !matches!(counted, ir::EventSpec::BecomesTarget { .. }) {
        return ordinal_value(lowering, event, counted, 1);
    }
    if super::super::event_becomes_target::first_friendly_target(event) {
        return super::super::event_becomes_target::lower(lowering, event);
    }
    first_for_object(lowering, event, counted)
}

/// "For the first time each turn" of the events of one object: a tap, a
/// placement of counters or a targeting, which the engine records for each object.
pub(super) fn first_for_object(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
) -> Lowered<NodeTrigger> {
    let mut trigger = super::lower_event(lowering, counted)?;
    // A permanent stays saddled until the turn ends (rule 702.171b), so it
    // becomes saddled one time in a turn.
    if trigger.alternatives.is_empty()
        && trigger.spec.event == TriggerEventKind::ObjectAct(ObjectAct::BecomesSaddled)
    {
        return Ok(trigger);
    }
    let recorded = |spec: &crate::TriggerSpec| {
        matches!(
            spec.event,
            TriggerEventKind::CountersPlaced(_)
                | TriggerEventKind::AnyCountersPlaced
                | TriggerEventKind::BecomesTarget
                | TriggerEventKind::PermanentTapped
        ) && spec.observation_condition.is_none()
    };
    // One count of a whole group is not a count of each of its objects.
    if !trigger.alternatives.is_empty()
        || !recorded(&trigger.spec)
        || trigger.spec.subject == TriggerSubject::SimultaneousMatching
    {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("turn history of the events of one object"),
        ));
    }
    trigger.spec.observation_condition = Some(TriggerObservationCondition::FirstForObjectThisTurn);
    Ok(trigger)
}

/// "Your first outlaw spell each turn" where the spells take a test that no
/// count of casts holds. The trigger watches each such cast and asks, as its
/// condition, for the place of that spell among the casts of the turn
/// (rules 601.2i and 603.2). A later cast does not change the place, so the
/// condition holds again as the ability resolves. `None` is another ability.
pub(in crate::oracle_node) fn cast_place(ability: &ir::Ability) -> Option<ir::Ability> {
    let mut rewritten = ability.clone();
    let ir::Ability::Triggered {
        event,
        intervening_if: intervening_if @ None,
        ..
    } = &mut rewritten
    else {
        return None;
    };
    let ir::EventSpec::NthEachTurn {
        event: counted,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(nth @ 1..),
            },
        count: ir::NthCount::PerPlayer,
    } = event
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: players @ ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells,
    } = counted.as_ref()
    else {
        return None;
    };
    if matches!(spells, ir::ObjectFilter::Any)
        || super::super::filter::cast_qualifier(spells).is_some()
    {
        return None;
    }
    *intervening_if = Some(ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter: ir::ObjectFilter::NthCast {
            ordinal: ir::Expr::Constant(*nth),
            spells: Box::new(spells.clone()),
            by: Some(players.clone()),
            scope: ir::CastScope::Turn,
        },
    });
    *event = (**counted).clone();
    Some(rewritten)
}

/// The event that brings a player's count this turn to a number: the
/// "second spell each turn" (rule 603.2).
pub(super) fn ordinal(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
    test: &ir::NumberTest,
    count: ir::NthCount,
) -> Lowered<NodeTrigger> {
    if let ir::NumberTest::AnyOf(tests) = test
        && count == ir::NthCount::PerPlayer
    {
        return either_draw(lowering, event, counted, test, tests);
    }
    if count == ir::NthCount::PerPlayer
        && after_the_first(test)
        && matches!(
            counted,
            ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                ..
            }
        )
    {
        return ordinal_value(lowering, event, counted, 0);
    }
    let nth = if let ir::NumberTest::Compare { comparison, value } = test
        && matches!(comparison, ir::Comparison::Equal)
        && let ir::Expr::Constant(nth) = value
    {
        u32::try_from(*nth).ok().filter(|nth| *nth >= 1)
    } else {
        None
    };
    let Some(nth) = nth else {
        return Err(lowering.field("test", |lowering| {
            lowering.refuse(
                "NumberTest",
                test,
                NodeCapability::Engine("trigger on other than one ordinal of a turn"),
            )
        }));
    };
    match count {
        ir::NthCount::PerPlayer => ordinal_value(lowering, event, counted, nth),
        ir::NthCount::AllPlayers => turn_ordinal(lowering, event, counted, nth),
    }
}

/// "A card" or "another card" than the source.
fn another_or_any_card(cards: &ir::ObjectFilter) -> bool {
    matches!(cards, ir::ObjectFilter::Any)
        || matches!(
            cards,
            ir::ObjectFilter::Not(excluded)
                if matches!(
                    excluded.as_ref(),
                    ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
                )
        )
}

/// "A spell other than the first spell each turn": the second or a later one.
fn after_the_first(test: &ir::NumberTest) -> bool {
    let ir::NumberTest::Compare {
        comparison,
        value: ir::Expr::Constant(value),
    } = test
    else {
        return false;
    };
    match comparison {
        ir::Comparison::NotEqual | ir::Comparison::Greater => *value == 1,
        ir::Comparison::GreaterOrEqual => *value == 2,
        ir::Comparison::Equal
        | ir::Comparison::Less
        | ir::Comparison::LessOrEqual
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => false,
    }
}

/// "Your first or second card each turn": one draw has one ordinal, so the
/// observers of the two numbers share the ability without a second trigger
/// (rules 121.2 and 603.2).
fn either_draw(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
    test: &ir::NumberTest,
    tests: &[ir::NumberTest],
) -> Lowered<NodeTrigger> {
    let mut numbers = Vec::new();
    for part in tests {
        if let ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: ir::Expr::Constant(nth),
        } = part
            && let Some(nth) = u32::try_from(*nth).ok().filter(|nth| *nth >= 1)
            && !numbers.contains(&nth)
        {
            numbers.push(nth);
        }
    }
    let draws = matches!(
        counted,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::Draws | ir::PlayerEvent::DrawsCard,
            objects: None,
            ..
        }
    );
    let whole = draws && numbers.len() == tests.len();
    let mut merged: Option<NodeTrigger> = None;
    for &nth in numbers.iter().filter(|_| whole) {
        let next = ordinal_value(lowering, event, counted, nth)?;
        match merged.as_mut() {
            Some(trigger) => trigger.alternatives.push(next.spec),
            None => merged = Some(next),
        }
    }
    merged.ok_or_else(|| {
        lowering.field("test", |lowering| {
            lowering.refuse(
                "NumberTest",
                test,
                NodeCapability::Engine("trigger on other than one ordinal of a turn"),
            )
        })
    })
}

/// "The fourth spell of a turn": one count for the casts of all players.
fn turn_ordinal(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
    ordinal: u32,
) -> Lowered<NodeTrigger> {
    let qualifier = if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::All,
        spells,
    } = counted
    {
        if matches!(spells, ir::ObjectFilter::Any) {
            Some(None)
        } else {
            super::super::filter::cast_qualifier(spells).map(Some)
        }
    } else {
        None
    };
    let Some(qualifier) = qualifier else {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("one count of these events for all players"),
        ));
    };
    let mut spec = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    spec.observation_condition =
        Some(TriggerObservationCondition::TurnSpellOrdinal { qualifier, ordinal });
    Ok(NodeTrigger::single(spec, true))
}

pub(super) fn ordinal_value(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    counted: &ir::EventSpec,
    nth: u32,
) -> Lowered<NodeTrigger> {
    if nth == 1
        && let ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects,
        } = counted
        && super::is_source(objects)
    {
        return first_attack(lowering, event, counted);
    }
    if nth == 1
        && let ir::EventSpec::Turn {
            point: ir::TurnPoint::CombatEnds,
            ..
        } = counted
    {
        return first_combat_end(lowering, counted);
    }
    if let Some((players, fact)) = grouped_act(counted) {
        return history_ordinal(lowering, counted, &players, fact, nth);
    }
    if let ir::EventSpec::Damage(damage) = counted
        && own_combat_damage_to_a_player(damage)
    {
        return damage_ordinal(lowering, counted, nth);
    }
    if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells,
    } = counted
        && !matches!(spells, ir::ObjectFilter::Any)
    {
        let scope = lowering.field("players", |lowering| {
            scope_of(players)
                .filter(|scope| *scope != TriggerControllerScope::Any)
                .ok_or_else(|| {
                    lowering.refuse(
                        "PlayerSet",
                        players,
                        NodeCapability::Engine("ordinal of qualified casts for these players"),
                    )
                })
        })?;
        let qualifier = lowering.field("spells", |lowering| {
            super::super::filter::cast_qualifier(spells).ok_or_else(|| {
                lowering.refuse(
                    "ObjectFilter",
                    spells,
                    NodeCapability::Engine("count of casts that tests each spell with a predicate"),
                )
            })
        })?;
        let mut spec = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
        spec.controller_scope = scope;
        spec.observation_condition = Some(TriggerObservationCondition::QualifiedSpellCastOrdinal {
            qualifier,
            ordinal: nth,
        });
        return Ok(NodeTrigger::single(spec, true));
    }
    if let ir::EventSpec::Player {
        event: player_event,
        players,
        objects: None,
    } = counted
        && let Some(fact) = counted_act(*player_event)
    {
        return history_ordinal(lowering, counted, players, fact, nth);
    }
    // "Cycle another card for the first time each turn": the history keeps
    // each card that the player cycles. The source watches from the
    // battlefield, so each card that it sees cycled is another one.
    if nth == 1
        && let ir::EventSpec::Discard {
            players,
            cards,
            source_only: false,
            kind: ir::DiscardKind::Cycling,
            grouping: ir::DiscardGrouping::Card,
        } = counted
        && another_or_any_card(cards)
    {
        return history_ordinal(lowering, counted, players, PlayerFact::CardsCycled, nth);
    }
    let (kind, players, observation) = if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::Any,
    } = counted
    {
        (
            TriggerEventKind::SpellCast,
            players,
            TriggerObservationCondition::SpellCastOrdinal(nth),
        )
    } else if let ir::EventSpec::Player {
        event: ir::PlayerEvent::Draws | ir::PlayerEvent::DrawsCard,
        players,
        objects: None,
    } = counted
    {
        (
            TriggerEventKind::DrawCard,
            players,
            TriggerObservationCondition::DrawOrdinal(nth),
        )
    } else if let ir::EventSpec::Player {
        event: ir::PlayerEvent::Expends,
        players,
        objects: None,
    } = counted
    {
        // The observer reads permanents (rules 113.6 and 700.14).
        if !lowering.battlefield_only() {
            return Err(lowering.refuse(
                TYPE,
                event,
                NodeCapability::Engine("player event observer zone"),
            ));
        }
        (
            TriggerEventKind::PlayerAction(crate::PlayerAction::Expend),
            players,
            TriggerObservationCondition::ManaSpentReaches(nth),
        )
    } else {
        return Err(lowering.refuse(TYPE, event, NodeCapability::Engine(uncounted(counted))));
    };
    let scope = lowering.field("event", |lowering| {
        let scope = if kind == TriggerEventKind::SpellCast {
            super::caster_scope(lowering, players)
        } else {
            scope_of(players)
        };
        scope.ok_or_else(|| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("trigger controller scope for this set of players"),
            )
        })
    })?;
    let mut spec = spec(kind, TriggerSubject::Any);
    spec.observation_condition = Some(observation);
    spec.controller_scope = scope;
    Ok(NodeTrigger::single(spec, true))
}

/// "At the end of the first combat phase": the step of the event is read with
/// the count of the combat phases that this turn has begun.
fn first_combat_end(lowering: &mut Lowering, counted: &ir::EventSpec) -> Lowered<NodeTrigger> {
    let mut trigger = lowering.field("event", |lowering| super::lower_event(lowering, counted))?;
    let observation = trigger.spec.observation_condition.take().map(Box::new);
    trigger.spec.observation_condition = Some(TriggerObservationCondition::AtEvent {
        condition: Box::new(count_is(
            lowering,
            PlayerFact::InFirstCombatPhase,
            1,
            true,
            false,
        )?),
        observation,
    });
    Ok(trigger)
}

/// Combat damage that this permanent deals to a player. One permanent deals
/// combat damage to one player in one step (rule 510.1b), so each record of
/// the history is one time.
fn own_combat_damage_to_a_player(damage: &ir::DamageEvent) -> bool {
    matches!(
        damage,
        ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            recipients: ir::DamageRecipients::Players(ir::PlayerSet::All),
            kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient | ir::DamageGrouping::Source,
            subject: ir::DamageSubject::Source,
        }
    )
}

/// "Deals combat damage to a player for the first time each turn": the history
/// keeps each damage with its source (rule 120.3).
fn damage_ordinal(
    lowering: &mut Lowering,
    counted: &ir::EventSpec,
    nth: u32,
) -> Lowered<NodeTrigger> {
    let mut trigger = lowering.field("event", |lowering| super::lower_event(lowering, counted))?;
    let observation = trigger.spec.observation_condition.take().map(Box::new);
    trigger.spec.observation_condition = Some(TriggerObservationCondition::AtEvent {
        condition: Box::new(damage_count_is(nth)),
        observation,
    });
    Ok(trigger)
}

fn damage_count_is(nth: u32) -> Program {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    let source = scope
        .source_object()
        .unwrap_or_else(|| scope.emitter.parameter(ValueType::Object));
    scope.emitter.require(Capability::StateQuery);
    let count = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CountMoves {
        out: count,
        moves: HistoryMoveQuery {
            event: HistoryEvent::DamageDealt {
                combat: Some(true),
                source: DamageSourceRole::Any,
                to: DamagedRole::AnyPlayer,
            },
            reduction: HistoryReduction::Count,
        },
        predicate: Some(ObjectPredicate::SameObject(0)),
        inputs: vec![source],
    });
    fail_unless_equal(scope, count, nth)
}

/// The acts that the turn history keeps once for each event.
fn counted_act(event: ir::PlayerEvent) -> Option<PlayerFact> {
    if matches!(event, ir::PlayerEvent::GainsLife) {
        Some(PlayerFact::LifeGainEvents)
    } else if matches!(event, ir::PlayerEvent::LosesLife) {
        Some(PlayerFact::LifeLossEvents)
    } else if matches!(event, ir::PlayerEvent::Scries) {
        Some(PlayerFact::Scries)
    } else if matches!(event, ir::PlayerEvent::RollsADie) {
        Some(PlayerFact::DiceRolled)
    } else {
        matches!(event, ir::PlayerEvent::Surveils).then_some(PlayerFact::Surveils)
    }
}

/// An event that moves "one or more" cards counts one time, whatever their
/// number (rule 603.2c): the history keeps the events of each player.
fn grouped_act(counted: &ir::EventSpec) -> Option<(ir::PlayerSet, PlayerFact)> {
    if let ir::EventSpec::Discard {
        players,
        cards,
        source_only: false,
        kind: ir::DiscardKind::Any,
        grouping: ir::DiscardGrouping::Player,
    } = counted
    {
        let fact = if matches!(cards, ir::ObjectFilter::Any) {
            PlayerFact::DiscardEvents
        } else if matches!(cards, ir::ObjectFilter::Not(land) if names_land(land)) {
            PlayerFact::NonlandDiscardEvents
        } else {
            return None;
        };
        return Some((players.clone(), fact));
    }
    // "One or more land cards are put into your graveyard from anywhere".
    let ir::EventSpec::Batch {
        event,
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    } = counted
    else {
        return None;
    };
    let ir::EventSpec::ZoneChange {
        objects: ir::ObjectFilter::AllOf(parts),
        from: None,
        to: ir::EventZone::Graveyard,
    } = event.as_ref()
    else {
        return None;
    };
    let [
        land,
        ir::ObjectFilter::OwnedBy(owners),
        ir::ObjectFilter::Not(token),
    ] = parts.as_slice()
    else {
        return None;
    };
    let yours = matches!(owners, ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    (names_land(land) && yours && matches!(token.as_ref(), ir::ObjectFilter::Token)).then(|| {
        let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        (you, PlayerFact::LandArrivalEvents)
    })
}

fn names_land(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
    )
}

/// "During their turn": the players of a counted act who are also the active
/// player.
fn in_own_turn(players: &ir::PlayerSet) -> Option<&ir::PlayerSet> {
    let ir::PlayerSet::Intersection(parts) = players else {
        return None;
    };
    let [base, ir::PlayerSet::One(ir::PlayerRef::Active)] = parts.as_slice() else {
        return None;
    };
    Some(base)
}

/// The observer tests the count after the history records its event, so the
/// first event of the turn counts one. The reading is one pass over the facts
/// of the turn for each new trigger. Another player than the controller is
/// named by the event.
fn history_ordinal(
    lowering: &mut Lowering,
    counted: &ir::EventSpec,
    players: &ir::PlayerSet,
    fact: PlayerFact,
    nth: u32,
) -> Lowered<NodeTrigger> {
    let (players, own_turn) = match in_own_turn(players) {
        Some(base) => (base, true),
        None => (players, false),
    };
    if scope_of(players).is_none() {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("turn count of the player who acts at observation"),
            )
        }));
    }
    // A card in a graveyard watches each counted act too (rule 113.6k).
    if !lowering.battlefield_only() && !lowering.graveyard_only() {
        return Err(lowering.refuse(
            TYPE,
            counted,
            NodeCapability::Engine("player event observer zone"),
        ));
    }
    // "In their turn" leaves the players of the act to the event itself.
    let acted = if own_turn && let ir::EventSpec::Player { event, objects, .. } = counted {
        Cow::Owned(ir::EventSpec::Player {
            event: *event,
            players: players.clone(),
            objects: objects.clone(),
        })
    } else {
        Cow::Borrowed(counted)
    };
    let mut trigger = lowering.field("event", |lowering| super::lower_event(lowering, &acted))?;
    let observation = trigger.spec.observation_condition.take().map(Box::new);
    let own = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    trigger.spec.observation_condition = Some(TriggerObservationCondition::AtEvent {
        condition: Box::new(count_is(lowering, fact, nth, own, own_turn)?),
        observation,
    });
    Ok(trigger)
}

fn count_is(
    lowering: &mut Lowering,
    fact: PlayerFact,
    nth: u32,
    own: bool,
    own_turn: bool,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    let player = if own {
        scope.controller()
    } else {
        scope.emitter.parameter(ValueType::Player)
    };
    let count = super::super::player_facts::read(&mut scope, player, fact);
    if own_turn {
        let active =
            super::super::players::lower_player(lowering, &mut scope, &ir::PlayerRef::Active)?;
        let theirs = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: theirs,
            kind: QueryKind::SamePlayer,
            inputs: vec![player, active],
        });
        scope.emitter.push(super::super::flow::conditional(
            theirs,
            false,
            Vec::new(),
            vec![Operation::Fail { code: 1 }],
        ));
    }
    let mut program = fail_unless_equal(scope, count, nth);
    if !own {
        vizier_content_magic::tag_event_parameter(&mut program, EventRole::Player, player);
    }
    Ok(program)
}

/// Close an event condition that holds when the count is `nth`.
fn fail_unless_equal(mut scope: Scope, count: Register, nth: u32) -> Program {
    let nth = scope.emitter.constant(i64::from(nth));
    let holds = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: holds,
        left: count,
        right: nth,
        comparison: IntegerComparison::Equal,
    });
    scope.emitter.push(super::super::flow::conditional(
        holds,
        false,
        Vec::new(),
        vec![Operation::Fail { code: 1 }],
    ));
    scope.emitter.finish(ProgramKind::TriggerEventCondition)
}

/// What the engine would have to keep to count this event.
fn uncounted(counted: &ir::EventSpec) -> &'static str {
    match counted {
        ir::EventSpec::Player { event, objects, .. } => uncounted_act(*event, objects.is_some()),
        ir::EventSpec::Spell { .. } => "turn history of copied spells",
        ir::EventSpec::Turn { .. } => "count of the steps of a turn",
        ir::EventSpec::Object { .. }
        | ir::EventSpec::Counters { .. }
        | ir::EventSpec::ClassLevel { .. }
        | ir::EventSpec::SagaChapter(_)
        | ir::EventSpec::Pair { .. }
        | ir::EventSpec::ObjectBecomes(_)
        | ir::EventSpec::ControlChanges { .. }
        | ir::EventSpec::ExploresCard { .. }
        | ir::EventSpec::WithOtherObject { .. } => "turn history of object events",
        ir::EventSpec::Activated { .. }
        | ir::EventSpec::PaysToActivate { .. }
        | ir::EventSpec::WhileActivating { .. }
        | ir::EventSpec::OptionalCostUnpaid { .. } => "turn history of ability activations",
        ir::EventSpec::OntoStack(_)
        | ir::EventSpec::Resolves(_)
        | ir::EventSpec::CausesTrigger { .. }
        | ir::EventSpec::SpellTargeting { .. }
        | ir::EventSpec::SpellOrActivation { .. } => "turn history of spells and abilities",
        ir::EventSpec::TappedForManaOf { .. } | ir::EventSpec::ManaAdded { .. } => {
            "turn history of mana production"
        }
        ir::EventSpec::Discard { .. } => "ordinal of a discard event",
        ir::EventSpec::ZoneChange { .. }
        | ir::EventSpec::ZoneChangeFromElsewhere { .. }
        | ir::EventSpec::NthCounter { .. }
        | ir::EventSpec::CountersOnPlayer { .. } => "ordinal of a zone or counter change",
        ir::EventSpec::Damage(_) => "ordinal of a damage event",
        ir::EventSpec::Attack { .. }
        | ir::EventSpec::Batch { .. }
        | ir::EventSpec::AttackUnblocked { .. }
        | ir::EventSpec::AllAttack(_)
        | ir::EventSpec::AttacksWith { .. }
        | ir::EventSpec::AttacksAsGroup { .. } => "ordinal of an attack or a simultaneous event",
        ir::EventSpec::BecomesTarget { .. } | ir::EventSpec::TargetsChosen { .. } => {
            "turn history of targeting events"
        }
        ir::EventSpec::AnyOf(_) => "one turn count over two events",
        ir::EventSpec::Filtered { .. } | ir::EventSpec::Caused { .. } => {
            "turn history of a qualified event"
        }
        ir::EventSpec::State { .. }
        | ir::EventSpec::StateWithPlayer { .. }
        | ir::EventSpec::Primitive { .. } => "ordinal of a state or primitive event",
        ir::EventSpec::FirstEachTurn(_)
        | ir::EventSpec::NthEachTurn { .. }
        | ir::EventSpec::FirstForObjectEachTurn(_)
        | ir::EventSpec::FirstEachGame(_) => "ordinal of an ordinal event",
    }
}

fn uncounted_act(event: ir::PlayerEvent, with_objects: bool) -> &'static str {
    match event {
        ir::PlayerEvent::GainsLife
        | ir::PlayerEvent::LosesLife
        | ir::PlayerEvent::Scries
        | ir::PlayerEvent::Surveils => {
            if with_objects {
                "turn history of the objects of a player act"
            } else {
                "turn history of this player act"
            }
        }
        ir::PlayerEvent::Draws
        | ir::PlayerEvent::DrawsCard
        | ir::PlayerEvent::DrawsRevealedCard
        | ir::PlayerEvent::RevealsFirstCardDrawn => "ordinal of a described draw",
        ir::PlayerEvent::Expends => "mana spent on spells this turn",
        ir::PlayerEvent::RollsADie
        | ir::PlayerEvent::RollsDice
        | ir::PlayerEvent::RollsPlanarDie
        | ir::PlayerEvent::RollsToVisit
        | ir::PlayerEvent::RollsNatural20
        | ir::PlayerEvent::RollsHighestNatural
        | ir::PlayerEvent::RollsPlanarBlank => "die rolls of a turn",
        ir::PlayerEvent::Investigates => "investigation count of a turn",
        ir::PlayerEvent::Attacks
        | ir::PlayerEvent::CommitsCrime
        | ir::PlayerEvent::SearchesLibrary
        | ir::PlayerEvent::LosesGame
        | ir::PlayerEvent::WinsCoinFlip
        | ir::PlayerEvent::Sacrifices
        | ir::PlayerEvent::PlaysLand
        | ir::PlayerEvent::UnlocksDoor
        | ir::PlayerEvent::TapsForMana
        | ir::PlayerEvent::ChaosEnsues
        | ir::PlayerEvent::SetsSchemeInMotion
        | ir::PlayerEvent::Planeswalks
        | ir::PlayerEvent::EncountersPhenomenon
        | ir::PlayerEvent::FullyUnlocksRoom
        | ir::PlayerEvent::EntersUnderControl
        | ir::PlayerEvent::EntersUnplayed
        | ir::PlayerEvent::DayNightChanges
        | ir::PlayerEvent::FinishVoting
        | ir::PlayerEvent::GameBegins
        | ir::PlayerEvent::LosesControl
        | ir::PlayerEvent::RingTempts
        | ir::PlayerEvent::CreatesToken
        | ir::PlayerEvent::Exerts
        | ir::PlayerEvent::Proliferates
        | ir::PlayerEvent::PlaysCardFromExile
        | ir::PlayerEvent::PlaysLandFromExile
        | ir::PlayerEvent::PutsOntoBattlefield
        | ir::PlayerEvent::GetsEnergy
        | ir::PlayerEvent::BecomesMonarch
        | ir::PlayerEvent::CompletesDungeon
        | ir::PlayerEvent::TapsPermanent
        | ir::PlayerEvent::PlaysCard
        | ir::PlayerEvent::Seeks
        | ir::PlayerEvent::VisitsAttraction
        | ir::PlayerEvent::Shuffles
        | ir::PlayerEvent::Conjures
        | ir::PlayerEvent::ConjuresOther
        | ir::PlayerEvent::Discovers
        | ir::PlayerEvent::Clashes
        | ir::PlayerEvent::WinsClash
        | ir::PlayerEvent::CollectsEvidence
        | ir::PlayerEvent::PutsSticker
        | ir::PlayerEvent::PutsNameSticker
        | ir::PlayerEvent::PutsAbilitySticker
        | ir::PlayerEvent::PutsArtSticker
        | ir::PlayerEvent::PlacesSticker
        | ir::PlayerEvent::Bends
        | ir::PlayerEvent::ChoosesRingBearer
        | ir::PlayerEvent::SolvesCase
        | ir::PlayerEvent::SelectsTargetsAtRandom
        | ir::PlayerEvent::SelectsModeAtRandom
        | ir::PlayerEvent::FlipsCoins
        | ir::PlayerEvent::Forages
        | ir::PlayerEvent::Foretells
        | ir::PlayerEvent::PaysLife
        | ir::PlayerEvent::GivesGift
        | ir::PlayerEvent::LosesCoinFlip
        | ir::PlayerEvent::TurnsFaceUp
        | ir::PlayerEvent::SacrificesForEmerge
        | ir::PlayerEvent::PaysCumulativeUpkeep
        | ir::PlayerEvent::DeclinesCumulativeUpkeep
        | ir::PlayerEvent::MillsCard
        | ir::PlayerEvent::Mills
        | ir::PlayerEvent::ManifestsDread
        | ir::PlayerEvent::FacesDilemma
        | ir::PlayerEvent::OpensAttraction
        | ir::PlayerEvent::ClaimsPrize
        | ir::PlayerEvent::DiscardsAtRandom
        | ir::PlayerEvent::PlaysLandNotFromHand
        | ir::PlayerEvent::BottomsWhileScrying
        | ir::PlayerEvent::PlaneswalksAway
        | ir::PlayerEvent::BecomesTarget
        | ir::PlayerEvent::UntapsDuringUntapStep
        | ir::PlayerEvent::Guesses
        | ir::PlayerEvent::GroupsIntoPiles
        | ir::PlayerEvent::UntapsPermanent => "turn history of this player act",
    }
}

#[test]
fn qualified_cast_ordinals_preserve_filter_and_refuse_unrepresentable_counts() {
    use super::{CardType, lower_event};
    use ir::{
        Comparison, EventSpec, Expr, NumberTest, ObjectFilter, ObjectState, PlayerRef, PlayerSet,
        SpellEvent,
    };
    use vizier_content_magic::SpellCastQualifier as Q;
    let spell = |filter| EventSpec::Spell {
        event: SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells: filter,
    };
    let numbered = |event, value| EventSpec::NthEachTurn {
        count: oracle_ir_grammar::model::ir::NthCount::PerPlayer,
        event: Box::new(event),
        test: NumberTest::Compare {
            comparison: Comparison::Equal,
            value: Expr::Constant(value),
        },
    };
    let types = ObjectFilter::AnyOf(vec![
        ObjectFilter::CardType(CardType::Sorcery),
        ObjectFilter::CardType(CardType::Instant),
    ]);
    for (filter, qualifier) in [
        (types, Q::InstantOrSorcery),
        (ObjectFilter::State(ObjectState::HasX), Q::ManaCostContainsX),
        (ObjectFilter::CardType(CardType::Instant), Q::Instant),
        (
            ObjectFilter::CardType(CardType::Enchantment),
            Q::Enchantment,
        ),
        (
            ObjectFilter::Not(Box::new(ObjectFilter::CardType(CardType::Creature))),
            Q::Noncreature,
        ),
        (
            ObjectFilter::Property {
                property: ir::Property::ColorCount,
                test: NumberTest::Compare {
                    comparison: Comparison::Greater,
                    value: Expr::Constant(1),
                },
            },
            Q::Multicolored,
        ),
    ] {
        let event = numbered(spell(filter), 2);
        let result = lower_event(&mut Lowering::default(), &event).unwrap();
        assert_eq!(
            result.spec.observation_condition,
            Some(TriggerObservationCondition::QualifiedSpellCastOrdinal {
                qualifier,
                ordinal: 2
            })
        );
        assert_eq!(result.spec.object_filter, None);
        assert_eq!(
            super::super::event_subject::Role::of(&result),
            super::super::event_subject::Role::CastSpell
        );
    }
    let bad_filter = ObjectFilter::AnyOf(vec![
        ObjectFilter::CardType(CardType::Instant),
        ObjectFilter::CardType(CardType::Creature),
    ]);
    assert!(lower_event(&mut Lowering::default(), &numbered(spell(bad_filter), 1)).is_err());
    assert!(
        lower_event(
            &mut Lowering::default(),
            &numbered(spell(ObjectFilter::State(ObjectState::HasX)), 0)
        )
        .is_err()
    );
    let all = EventSpec::Spell {
        event: SpellEvent::Cast,
        players: PlayerSet::All,
        spells: ObjectFilter::State(ObjectState::HasX),
    };
    assert!(lower_event(&mut Lowering::default(), &numbered(all, 1)).is_err());
    let first = EventSpec::FirstEachTurn(Box::new(spell(ObjectFilter::State(ObjectState::HasX))));
    assert_eq!(
        lower_event(&mut Lowering::default(), &first)
            .unwrap()
            .spec
            .observation_condition,
        Some(TriggerObservationCondition::QualifiedSpellCastOrdinal {
            qualifier: Q::ManaCostContainsX,
            ordinal: 1
        })
    );
}
