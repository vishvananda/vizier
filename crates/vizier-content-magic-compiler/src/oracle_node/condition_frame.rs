//! A condition as a read-only program that fails when the condition is false.
//!
//! The consumer evaluates the program whenever a rule asks for the condition,
//! so one lowering serves each check of an intervening "if" (rule 603.4). A
//! program changes no state: every read in it sees the same game state.
//!
//! `Return` accepts and `Fail` refuses. A disjunction and "some player" run
//! what follows them for each way to hold, and fall through otherwise.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::EventRole;
use vizier_rules::{
    Capability, ObjectPredicate, ObjectRelationKind, ObjectStateFact, Operation, Program,
    ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

use super::bindings::{Bindings, EventAmount, EventPlayer, Scope};
use super::context::{Host, Lowered, Lowering, NodeCapability};
use super::{attachment, combat_objects, condition_leaf, filter, flow, object_test, players};

/// What the consumer of the program can supply to it.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts about the consumer"
)]
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    /// The slot named by a refusal.
    pub slot: &'static str,
    /// The consumer evaluates every program, not only a single comparison.
    pub general: bool,
    /// The consumer supplies the ability's source, live or last known.
    pub source: bool,
    /// The event's subject is the ability's source.
    pub subject_is_source: bool,
    /// The consumer can supply the player whose step it is.
    pub step_player: bool,
    /// The observer of every event of the trigger stores the event's object,
    /// which the program reads by its role (rule 603.4).
    pub event_object: bool,
    /// The consumer asks only as the event happens, so the object of the
    /// event is still where the event found it and each of its facts can be
    /// read.
    pub event_object_present: bool,
    /// The consumer asks only while the source is in its zone, so a test on
    /// the source can read every characteristic.
    pub live: bool,
    /// The event is a cast, and the trigger keeps the mana spent on the spell.
    pub event_spell: bool,
    /// Each event is an attack by the source, so the source has a defending
    /// player for this condition even after it leaves combat (rule 508.5a).
    pub source_attacked: bool,
}

impl Frame {
    fn refuse(self, lowering: &mut Lowering, condition: &ir::Condition) -> super::context::Refused {
        lowering.refuse("Condition", condition, NodeCapability::Slot(self.slot))
    }
}

/// A test that fails when its object is absent cannot be negated.
const ABSENT_NEGATION: &str = "negated test that can have no object";

/// A comparison of a number that no public live read supplies, named for the
/// refusal. The test is linear in the depth of the event.
pub(super) fn unread_count(condition: &ir::Condition) -> Option<&'static str> {
    let ir::Condition::Compare { left, .. } = condition else {
        return None;
    };
    if let ir::Expr::EventHistory { event, .. } = left {
        return unread_event(event);
    }
    if let ir::Expr::PlayerNumber {
        number: ir::PlayerNumber::UnspentMana | ir::PlayerNumber::UnspentManaOf(_),
        ..
    } = left
    {
        return Some("no live count of unspent mana");
    }
    if let ir::Expr::CountObjects(objects) = left
        && let ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::State(ir::ObjectState::HasSticker),
            ..
        } = objects.as_ref()
    {
        return Some("no live count of stickers");
    }
    None
}

fn unread_event(event: &ir::EventSpec) -> Option<&'static str> {
    if let ir::EventSpec::Batch { event, .. } = event {
        return unread_event(event);
    }
    if let ir::EventSpec::Counters {
        change: ir::CounterChange::Put,
        ..
    } = event
    {
        return Some("no live count of counters put this turn");
    }
    let ir::EventSpec::Player { event, .. } = event else {
        return None;
    };
    if matches!(
        event,
        ir::PlayerEvent::RollsADie | ir::PlayerEvent::RollsDice
    ) {
        return Some("no live count of dice rolled");
    }
    matches!(event, ir::PlayerEvent::VisitsAttraction)
        .then_some("no live count of Attraction visits")
}

/// The program's parameters are the controller alone, the source and the
/// controller, or the controller and the step player. The object of the event
/// can follow them, under its role. A condition that does not read the source
/// must not depend on it.
pub(super) fn lower(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
) -> Lowered<Program> {
    observed(lowering, condition, frame, Moment::Standing)
}

/// A condition of an event whose observer stores "that player", which the
/// program reads by its role (rule 603.2).
pub(super) fn lower_with_event_player(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
) -> Lowered<Program> {
    observed(lowering, condition, frame, Moment::OfPlayer)
}

/// A condition of an attack on another player, grouped by the attacked one:
/// the observer stores that player, and the attacker is the active player.
pub(super) fn lower_with_attacked_player(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
) -> Lowered<Program> {
    observed(lowering, condition, frame, Moment::OfAttacked)
}

/// A condition of an event that has an amount, such as the damage dealt,
/// which the program reads by its role (rule 603.2).
pub(super) fn lower_with_event_amount(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
) -> Lowered<Program> {
    observed(lowering, condition, frame, Moment::OfAmount)
}

fn observed(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
    moment: Moment,
) -> Lowered<Program> {
    if !frame.source {
        return program(lowering, condition, frame, false, moment);
    }
    if let Some(program) =
        lowering.trial(|lowering| program(lowering, condition, frame, false, moment))
    {
        return Ok(program);
    }
    program(lowering, condition, frame, true, moment)
}

/// When a condition is asked, where that changes what it can read.
#[derive(Clone, Copy)]
enum Moment {
    Standing,
    /// Standing, with the player of the event.
    OfPlayer,
    /// Standing, with the attacked player of an attack on another player.
    OfAttacked,
    /// Standing, with the amount of the event.
    OfAmount,
    BeforeCast,
    Entering,
}

/// A condition on how the source enters the battlefield, asked before the
/// move (rule 614.12).
pub(super) fn lower_entry(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
) -> Lowered<Program> {
    if let Some(program) =
        lowering.trial(|lowering| program(lowering, condition, frame, false, Moment::Entering))
    {
        return Ok(program);
    }
    program(lowering, condition, frame, true, Moment::Entering)
}

/// A condition on casting the spell itself, which is checked before the
/// history records that cast (rule 601.2f). `with_source` gives the program
/// the spell, so that a scan can leave it out.
pub(super) fn lower_before_cast(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
    with_source: bool,
) -> Lowered<Program> {
    program(lowering, condition, frame, with_source, Moment::BeforeCast)
}

fn program(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    frame: Frame,
    with_source: bool,
    moment: Moment,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.spell_unrecorded = matches!(moment, Moment::BeforeCast);
    scope.entering_source = matches!(moment, Moment::Entering);
    scope.live_condition = frame.live;
    scope.condition_object = frame.event_object;
    scope.condition_source_subject = frame.subject_is_source;
    if matches!(moment, Moment::OfAmount) {
        scope.damage_amount = EventAmount::Available;
    }
    if frame.event_spell {
        scope.subject_role = super::event_subject::Role::CastSpell;
    }
    let mut expected = Vec::new();
    if with_source {
        scope.bindings = Bindings::with_source();
        expected.extend(scope.source_object());
    } else if frame.step_player {
        scope.event_player = EventPlayer::Available;
    }
    // A step condition without the source binds its player by position.
    let player_role = matches!(moment, Moment::OfPlayer)
        && matches!(scope.event_player, EventPlayer::Unavailable);
    if player_role {
        scope.event_player = EventPlayer::Requested;
    }
    if matches!(moment, Moment::OfAttacked) {
        scope.event_player = EventPlayer::GroupAttacked(None);
    }
    let source = expected.first().copied();
    expected.push(scope.controller());

    let (test, inverted) = flow::polarity(condition);
    let equivalent = condition_leaf::normalized(test);
    let test = equivalent.as_ref().unwrap_or(test);
    // What the card keeps of its cast is one test, not two.
    let held = super::cast_facts::held_condition(test, lowering.optional_cost()).is_some();
    // Void is one query of the game, not two tests.
    let compound = !held
        && !super::turn_history::void_history(test)
        && (matches!(
            test,
            ir::Condition::AllOf(_) | ir::Condition::AnyOf(_) | ir::Condition::ExistsPlayer { .. }
        ) || quantified(test).is_some()
            || host_can_be_absent(lowering, test));
    if compound {
        if !frame.general {
            return Err(frame.refuse(lowering, condition));
        }
        let accept: &mut Then<'_> = &mut |_, scope| {
            scope.emitter.push(Operation::Return);
            Ok(())
        };
        when(
            lowering,
            &mut scope,
            (frame, source),
            test,
            inverted,
            false,
            accept,
        )?;
        scope.emitter.push(Operation::Fail { code: 1 });
    } else {
        if inverted && (counts_defender(test) && !frame.source_attacked || tests_top_card(test)) {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine(ABSENT_NEGATION),
            ));
        }
        let holds = leaf(lowering, &mut scope, (frame, source), test)?;
        scope.emitter.push(flow::conditional(
            holds,
            inverted,
            Vec::new(),
            vec![Operation::Fail { code: 1 }],
        ));
    }
    let event_player = if let EventPlayer::Read(player) = scope.event_player {
        expected.push(player);
        player_role.then_some(player)
    } else if let EventPlayer::GroupAttacked(Some(player)) = scope.event_player {
        expected.push(player);
        Some(player)
    } else {
        None
    };
    let event_object = scope.observed_object;
    expected.extend(event_object);
    expected.extend(scope.spell_payment);
    let event_amount = if let EventAmount::Read(amount) = scope.damage_amount {
        expected.push(amount);
        Some(amount)
    } else {
        None
    };
    let mut program = scope.emitter.finish(ProgramKind::TriggerCondition);
    if compound {
        // Nothing follows the final refusal. A test that refuses inside its
        // loop accepts on the outer path, so no refusal follows it either.
        program.operations.pop();
        if let [.., Operation::Return, Operation::Fail { .. }] = program.operations.as_slice() {
            program.operations.pop();
        }
    }
    // With a role the engine gives the source as its current or last known
    // information, so every read of it has an answer (rule 608.2h).
    let retained = frame.live
        // An entering card has not left the zone that it enters from.
        || matches!(moment, Moment::Entering)
        || event_object.is_some()
        || event_player.is_some()
        || source.is_none_or(|source| reads_retained_source(&program.operations, source));
    // The values of an event go to the program in the order of `expected`,
    // whatever order the tests read them in.
    let same = program.parameters.len() == expected.len()
        && expected
            .iter()
            .all(|value| program.parameters.contains(value));
    if same {
        program.parameters.clone_from(&expected);
    }
    if !same || !program.captures.is_empty() || !retained {
        let gap = if retained {
            "operand that a condition program does not take"
        } else {
            "read of a departed source in this condition"
        };
        return Err(lowering.refuse("Condition", condition, NodeCapability::Engine(gap)));
    }
    // With one role, each value of the event needs its role.
    if let Some(event_object) = event_object {
        vizier_content_magic::tag_event_parameter(&mut program, EventRole::Object, event_object);
    }
    if let Some(event_player) = event_player {
        vizier_content_magic::tag_event_parameter(&mut program, EventRole::Player, event_player);
    }
    if let Some(event_amount) = event_amount {
        vizier_content_magic::tag_event_parameter(&mut program, EventRole::Amount, event_amount);
    }
    Ok(program)
}

type Then<'a> = dyn FnMut(&mut Lowering, &mut Scope) -> Lowered<()> + 'a;

/// Emit `then` where `condition` holds. Another way to hold can follow when
/// `alternative` is set, so only the end of the program may refuse there.
fn when(
    lowering: &mut Lowering,
    scope: &mut Scope,
    frame: (Frame, Option<Register>),
    condition: &ir::Condition,
    inverted: bool,
    alternative: bool,
    then: &mut Then<'_>,
) -> Lowered<()> {
    if let Some(equivalent) = condition_leaf::normalized(condition) {
        return when(
            lowering,
            scope,
            frame,
            &equivalent,
            inverted,
            alternative,
            then,
        );
    }
    if let ir::Condition::Not(inner) = condition {
        return lowering.field("Not", |lowering| {
            when(lowering, scope, frame, inner, !inverted, alternative, then)
        });
    }
    if let ir::Condition::AllOf(parts) | ir::Condition::AnyOf(parts) = condition {
        let (name, every) = if matches!(condition, ir::Condition::AllOf(_)) {
            ("AllOf", !inverted)
        } else {
            ("AnyOf", inverted)
        };
        if parts.is_empty() {
            return Err(frame.0.refuse(lowering, condition));
        }
        if every {
            return lowering.field(name, |lowering| {
                all(lowering, scope, frame, parts, inverted, alternative, then)
            });
        }
        return lowering
            .each(name, parts, |lowering, part| {
                when(lowering, scope, frame, part, inverted, true, then)
            })
            .map(|_| ());
    }
    if let ir::Condition::ExistsPlayer {
        players,
        binding,
        condition: inner,
    } = condition
    {
        // "No player" refuses in the loop, so it cannot be one of several
        // ways to hold.
        if inverted && alternative {
            return Err(frame.0.refuse(lowering, condition));
        }
        let visited = lowering.field("players", |lowering| {
            players::visited_players(lowering, scope, players)
        })?;
        let order = (matches!(players, ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..))
            && players::reads_history(inner))
        .then(|| players::of_the_game(scope));
        players::each_player_with_order(
            scope,
            visited,
            players::Timing::TurnOrder,
            order,
            |scope, player| {
                let outer = scope.loop_player.replace((binding.0, player));
                let lowered = lowering.field("condition", |lowering| {
                    if inverted {
                        let fail: &mut Then<'_> = &mut |_, scope| {
                            scope.emitter.push(Operation::Fail { code: 1 });
                            Ok(())
                        };
                        when(lowering, scope, frame, inner, false, true, fail)
                    } else {
                        when(lowering, scope, frame, inner, false, true, then)
                    }
                });
                scope.loop_player = outer;
                lowered
            },
        )?;
        return if inverted {
            then(lowering, scope)
        } else {
            Ok(())
        };
    }
    if let Some(quantified) = quantified(condition) {
        // Only "some player" holds when the visit finds one.
        let inverted = inverted == matches!(quantified, Quantified::Exists(_));
        // "No player" refuses in the loop, as for "some player" above.
        if inverted && alternative {
            return Err(frame.0.refuse(lowering, condition));
        }
        let visited = lowering.field("players", |lowering| match quantified {
            Quantified::Exists(players) | Quantified::Absent(players) => {
                players::visited_players(lowering, scope, players)
            }
            Quantified::Every {
                base,
                binding,
                condition,
            } => players::failing_players(lowering, scope, base, (binding, condition)),
        })?;
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, _| {
            if inverted {
                scope.emitter.push(Operation::Fail { code: 1 });
                Ok(())
            } else {
                then(lowering, scope)
            }
        })?;
        return if inverted {
            then(lowering, scope)
        } else {
            Ok(())
        };
    }
    // With no host the branch below is not taken for either polarity, so a
    // negated test would refuse a condition that holds. An empty library has
    // no top card, and a negated test of it would hold for no card.
    if inverted
        && (host_can_be_absent(lowering, condition) && !lowering.guards.changes_host_only
            || tests_top_card(condition))
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(ABSENT_NEGATION),
        ));
    }
    // The test that the source attacks ends the program when it fails, so
    // the count cannot be negated or be one of several ways to hold.
    if (inverted || alternative) && counts_defender(condition) && !frame.0.source_attacked {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(ABSENT_NEGATION),
        ));
    }
    let holds = leaf(lowering, scope, frame, condition)?;
    scope.emitter.open_block();
    let lowered = then(lowering, scope);
    let operations = scope.emitter.close_block();
    lowered?;
    scope
        .emitter
        .push(flow::conditional(holds, inverted, operations, Vec::new()));
    Ok(())
}

fn all(
    lowering: &mut Lowering,
    scope: &mut Scope,
    frame: (Frame, Option<Register>),
    parts: &[ir::Condition],
    inverted: bool,
    alternative: bool,
    then: &mut Then<'_>,
) -> Lowered<()> {
    let [first, rest @ ..] = parts else {
        return then(lowering, scope);
    };
    when(
        lowering,
        scope,
        frame,
        first,
        inverted,
        alternative,
        &mut |lowering, scope| all(lowering, scope, frame, rest, inverted, alternative, then),
    )
}

/// A count of the players who pass a test, compared so that no number is
/// needed: only whether one exists, or whether all of them pass.
enum Quantified<'a> {
    /// "If an opponent ..."
    Exists(&'a ir::PlayerSet),
    /// "If there is no monarch."
    Absent(&'a ir::PlayerSet),
    /// "If each player has ...", "if your opponents control no ...": the
    /// passing members of `base` are as many as `base` has.
    Every {
        base: &'a ir::PlayerSet,
        binding: u32,
        condition: &'a ir::Condition,
    },
}

/// A count of players without such a test has its own numeric owner.
fn quantified(condition: &ir::Condition) -> Option<Quantified<'_>> {
    let ir::Condition::Compare {
        left: ir::Expr::CountPlayers(players),
        test: ir::NumberTest::Compare { comparison, value },
    } = condition
    else {
        return None;
    };
    if let ir::Expr::CountPlayers(base) = value {
        let (ir::Comparison::Equal, ir::PlayerSet::Intersection(parts)) = (comparison, players)
        else {
            return None;
        };
        let [first, second] = parts.as_slice() else {
            return None;
        };
        let is_base = |set: &ir::PlayerSet| {
            matches!(
                (base, set),
                (ir::PlayerSet::All, ir::PlayerSet::All)
                    | (
                        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
                    )
            )
        };
        let tested = if is_base(first) {
            second
        } else if is_base(second) {
            first
        } else {
            return None;
        };
        let ir::PlayerSet::Matching { binding, condition } = tested else {
            return None;
        };
        return Some(Quantified::Every {
            base,
            binding: binding.0,
            condition,
        });
    }
    let ir::Expr::Constant(value) = value else {
        return None;
    };
    let tested = |set: &ir::PlayerSet| matches!(set, ir::PlayerSet::Matching { .. });
    if !tested(players)
        && !matches!(players, ir::PlayerSet::Intersection(parts) if parts.iter().any(tested))
    {
        return None;
    }
    if matches!(
        (comparison, value),
        (ir::Comparison::GreaterOrEqual, 1)
            | (ir::Comparison::Greater | ir::Comparison::NotEqual, 0)
    ) {
        return Some(Quantified::Exists(players));
    }
    matches!(
        (comparison, value),
        (ir::Comparison::Equal | ir::Comparison::LessOrEqual, 0) | (ir::Comparison::Less, 1)
    )
    .then_some(Quantified::Absent(players))
}

/// A test on the object that the source is attached to, when nothing states
/// that the source always has one. An Equipment can be unattached (rule
/// 301.5c); the test then has no answer.
fn host_can_be_absent(lowering: &Lowering, condition: &ir::Condition) -> bool {
    let reads_host = matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::AttachedTo(_) | ir::ObjectRef::AttachedToCurrentOrLastKnown(_),
            ..
        }
    ) || matches!(
        condition,
        ir::Condition::Compare { left: ir::Expr::CountObjects(objects), .. }
            if combat_objects::counts_host_attachments(objects)
    );
    !matches!(lowering.host, Some(Host::Typed(_))) && reads_host
}

/// A test on the top card of a library or graveyard.
fn tests_top_card(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches { object, .. }
            if object_test::top_of_zone(object).is_some()
    )
}

/// "Defending player controls ...": a count of the permanents of the
/// defending player of the source.
fn counts_defender(condition: &ir::Condition) -> bool {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        ..
    } = condition
    else {
        return false;
    };
    let objects = if let ir::ObjectSet::Matching { objects, .. } = objects.as_ref() {
        objects
    } else {
        objects
    };
    let ir::ObjectSet::Zone { scope, filter, .. } = objects.as_ref() else {
        return false;
    };
    combat_objects::defender_pool(scope, filter).is_some()
}

/// The Boolean of one test.
fn leaf(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (frame, source): (Frame, Option<Register>),
    condition: &ir::Condition,
) -> Lowered<Register> {
    if let Some(holds) = super::held_as_cast::read(lowering, scope, condition) {
        return Ok(holds);
    }
    if super::turn_history::void_history(condition) {
        return flow::lower_condition(lowering, scope, condition);
    }
    // A comparison and the active player have their own owners. The other
    // readings of `flow` depend on the frame of a resolving ability.
    if counts_defender(condition) && frame.source_attacked && source.is_some() {
        scope.defending_player_tested = true;
        let holds = flow::lower_condition(lowering, scope, condition);
        scope.defending_player_tested = false;
        return holds;
    }
    if counts_defender(condition) {
        let Some(source) = source.filter(|_| frame.live) else {
            // A source that left combat keeps its defending player (rule
            // 508.5a), and only a live read of the attack ends the program.
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("defending player of an attacker that left combat"),
            ));
        };
        // With no defending player the condition is false (rule 508.5).
        let attacking = flow::object_matches(
            lowering,
            scope,
            source,
            ObjectPredicate::Attacking,
            Vec::new(),
        )?;
        scope.emitter.push(flow::conditional(
            attacking,
            false,
            Vec::new(),
            vec![Operation::Fail { code: 1 }],
        ));
        scope.defending_player_tested = true;
        let holds = flow::lower_condition(lowering, scope, condition);
        scope.defending_player_tested = false;
        return holds;
    }
    if matches!(
        condition,
        ir::Condition::Compare { .. } | ir::Condition::PlayerIsActive(_)
    ) {
        return flow::lower_condition(lowering, scope, condition);
    }
    // A test of the turn alone reads no input of the event.
    if !frame.general && !matches!(condition, ir::Condition::Window(_)) {
        return Err(frame.refuse(lowering, condition));
    }
    if let ir::Condition::PlayerState { player, state } = condition {
        return player_state(lowering, scope, condition, player, *state);
    }
    if let ir::Condition::ObjectMatches { object, filter } = condition {
        return object_test(lowering, scope, (frame, source), condition, object, filter);
    }
    if let Some(holds) = condition_leaf::read(lowering, scope, condition) {
        return holds;
    }
    if let Some(holds) = super::recorded_moves::arrival_test(lowering, scope, condition) {
        return holds;
    }
    Err(lowering.refuse("Condition", condition, condition_leaf::gap(condition)))
}

fn player_state(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    player: &ir::PlayerRef,
    state: ir::PlayerState,
) -> Lowered<Register> {
    if let Some(holds) = super::player_facts::state(lowering, scope, player, state) {
        return holds;
    }
    Err(lowering.refuse("Condition", condition, condition_leaf::gap(condition)))
}

/// The object of the event, which the program takes as one parameter.
pub(super) fn event_object(scope: &mut Scope) -> Register {
    if let Some(object) = scope.observed_object {
        return object;
    }
    let object = scope.emitter.parameter(ValueType::Object);
    scope.observed_object = Some(object);
    object
}

/// A test on the object of the event, on the source, or on the permanent that
/// the source is attached to. An Aura
/// always has a host when it is observed (rule 704.5m). Another source can
/// have none, so a missing host skips the branch, including when the
/// predicate on that host is negative. The second check of an intervening
/// "if" can read a source that has left (rule 608.2h), so the test reads only
/// retained characteristics.
fn object_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (frame, source): (Frame, Option<Register>),
    condition: &ir::Condition,
    object: &ir::ObjectRef,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    // The observer of a damage watch keeps the damaged permanent, which the
    // turn's history answers for after it left. The trigger refuses a watch
    // that does not keep it.
    if frame.general
        && !frame.live
        && matches!(object, ir::ObjectRef::Damage(ir::DamageSubject::Recipient))
        && super::excess_history::was_dealt_excess(filter)
    {
        let damaged = event_object(scope);
        return Ok(super::excess_history::any(scope, damaged));
    }
    // Only a condition that is read from the current state can look at it.
    if let Some((player, zone)) = object_test::top_of_zone(object)
        && frame.live
    {
        return object_test::top_card(lowering, scope, condition, player, zone, filter);
    }
    if let Some(count) = object_test::in_zone(object, filter) {
        if object_test::zone_outside_abilities(lowering.zones.as_deref(), filter) {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("trigger of a card outside the zones of its ability"),
            ));
        }
        return leaf(lowering, scope, (frame, source), &count);
    }
    let is_source = matches!(object, ir::ObjectRef::Source)
        || (matches!(object, ir::ObjectRef::EventSubject) && frame.subject_is_source);
    let tested =
        if !is_source && matches!(object, ir::ObjectRef::EventSubject) && frame.event_object {
            event_object(scope)
        } else if let ir::ObjectRef::AttachedTo(attachment)
        | ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) = object
            && (matches!(
                lowering.host,
                Some(Host::Typed(_) | Host::AnyPermanent | Host::EquippedCreature)
            ) || frame.live)
        {
            attachment::attached_host_object(lowering, scope, object, attachment)?
        } else if is_source {
            source.ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            })?
        } else {
            let gap = if let ir::ObjectRef::EventSubject = object {
                "object of this observed event in a condition"
            } else if let ir::ObjectRef::EventStackObject = object {
                "test of the stack object of an event"
            } else if let ir::ObjectRef::AttachedTo(_)
            | ir::ObjectRef::AttachedToCurrentOrLastKnown(_) = object
            {
                "host of the source in this condition"
            } else {
                "object that a condition of an event does not supply"
            };
            return Err(lowering.refuse("Condition", condition, NodeCapability::Engine(gap)));
        };
    // An intervening test of membership in a linked color pair is true
    // when the intersection is nonempty at this check (rule 603.4).
    if frame.general
        && frame.event_spell
        && frame.event_object
        && !is_source
        && matches!(object, ir::ObjectRef::EventSubject)
        && matches!(filter, ir::ObjectFilter::Chosen(ir::ValueKind::Color))
        && lowering.entry_value == Some(super::replacement::EntryChoice::ColorPair)
        && let Some(source) = source
    {
        let count = super::values::matching_colors(scope, source, tested);
        let zero = scope.emitter.constant(0);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out,
            left: count,
            right: zero,
            comparison: vizier_rules::IntegerComparison::GreaterThan,
        });
        return Ok(out);
    }
    // The observer retains this exact cast spell for both checks of the
    // intervening condition. This is not a condition on an entering source.
    if frame.general
        && frame.event_spell
        && frame.event_object
        && !is_source
        && matches!(object, ir::ObjectRef::EventSubject)
        && matches!(
            filter,
            ir::ObjectFilter::State(ir::ObjectState::SnowManaOfOwnColorSpent)
        )
    {
        let test = vizier_content_magic::CastTest {
            fact: vizier_content_magic::CastFact::SnowManaOfOwnColorSpent,
            negated: false,
        };
        let code = scope.emitter.constant(i64::from(test.code()));
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectCastTest,
            inputs: vec![tested, code],
        });
        return Ok(out);
    }
    if let Some(about) = super::candidate_about::condition(filter, object) {
        return lowering.field("filter", |lowering| {
            leaf(lowering, scope, (frame, source), &about)
        });
    }
    if let Some(holds) = super::filtered_history::cast_ordinal_test(lowering, scope, filter, tested)
    {
        return holds;
    }
    let parity = lowering.field("filter", |lowering| {
        object_test::counter_parity(lowering, filter).transpose()
    })?;
    if let Some(parity) = parity {
        return Ok(parity.push(scope, tested));
    }
    // "It entered this turn" is a fact of the object, not a history search.
    let entered = if let ir::ObjectFilter::Condition(history) = filter {
        super::turn_history::entered_this_turn(history)
    } else {
        false
    };
    let cast_record = scope.entering_source
        && is_source
        && crate::oracle_node::replacement::reads_cast_record(condition);
    let kicked_with = if is_source {
        super::kicker::named_cost(lowering, filter).transpose()?
    } else {
        None
    };
    let (predicate, zone, inputs) = if let Some(predicate) = kicked_with {
        (Some(predicate), false, Vec::new())
    } else if let Some(predicate) = filter::became_blocked(filter) {
        (Some(predicate), false, Vec::new())
    } else if entered {
        let fact = ObjectStateFact::EnteredThisTurn;
        (Some(ObjectPredicate::State(fact)), false, Vec::new())
    } else {
        // The program performs the predicate, so it can compute a bound such
        // as the source's power. An entering card still holds its cast record.
        let selection = lowering.field("filter", |lowering| {
            if cast_record {
                filter::lower_entering(lowering, scope, filter)
            } else {
                filter::lower_performed(lowering, scope, filter)
            }
        })?;
        (
            selection.predicate,
            selection.zone.is_some(),
            selection.inputs,
        )
    };
    let Some(predicate) = predicate.filter(|_| !zone) else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("retained object condition"),
        ));
    };
    let present =
        frame.event_object_present && !is_source && matches!(object, ir::ObjectRef::EventSubject);
    if !frame.live
        && !present
        && !cast_record
        && !super::object_condition::answers_after_leaving(&predicate)
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(super::trigger::retention_gap(&predicate)),
        ));
    }
    flow::object_matches(lowering, scope, tested, predicate, inputs)
}

/// The engine retains what the shared predicate reads of a departed source,
/// its identity, its numbers and its counters. It does not answer every other
/// query about it.
fn reads_retained_source(operations: &[Operation], source: Register) -> bool {
    operations.iter().all(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return reads_retained_source(then_operations, source)
                && reads_retained_source(else_operations, source);
        }
        if let Operation::ForEach { operations, .. } = operation {
            return reads_retained_source(operations, source);
        }
        if let Operation::Query { kind, inputs, .. } = operation {
            return !inputs.contains(&source)
                || matches!(
                    kind,
                    QueryKind::ObjectInSet
                        // The engine keeps the declared defender with the
                        // object (rule 508.5a).
                        | QueryKind::DefendingPlayer
                        | QueryKind::AttachedObject
                        | QueryKind::ObjectPower
                        | QueryKind::ObjectToughness
                        | QueryKind::ObjectManaValue
                        | QueryKind::ObjectReferenceCounterCount
                );
        }
        // The engine keeps the defending player of an attacker that left
        // (rule 508.5a), so their permanents can still be selected.
        if let Operation::Select {
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs,
            ..
        } = operation
            && let [subject, tag] = inputs[..]
            && subject == source
        {
            return operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ConstInt { out, value } if *out == tag
                        && *value == ObjectRelationKind::DefendingPlayerPermanents.runtime_tag()
                )
            });
        }
        // The record of the cards exiled with an object stays with its last
        // known information (rules 607.2a and 608.2h).
        !matches!(operation, Operation::Select { selector, inputs, .. }
            if *selector != SelectorKind::ObjectsExiledWithObject && inputs.contains(&source))
    })
}

#[cfg(test)]
mod equipment_host_tests {
    use super::*;
    use vizier_rules::{PairAct, PairRole};

    #[test]
    fn negative_damage_predicate_is_inside_the_host_test() {
        let condition: ir::Condition = serde_json::from_value(serde_json::json!({
            "kind":"ObjectMatches", "args":{
                "object":{"kind":"AttachedTo","args":{"kind":"Source"}},
                "filter":{"kind":"Condition","args":{"kind":"Not","args":{
                    "kind":"Compare","args":{
                        "left":{"kind":"EventHistory","args":{
                            "event":{"Damage":{
                                "grouping":"SourceRecipient","kind":"Combat",
                                "recipients":{"Objects":{"kind":"CardType","args":"Creature"}},
                                "source_kind":"Permanent","subject":"Source",
                                "sources":{"kind":"SameObject","args":{"kind":"Candidate"}}
                            }},
                            "measure":"Occurrences","window":"ThisTurn"
                        }},
                        "test":{"kind":"Compare","args":{
                            "comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}
                        }}
                    }
                }}}
            }
        }))
        .unwrap();
        let frame = Frame {
            slot: "intervening if",
            general: true,
            source: true,
            subject_is_source: false,
            step_player: true,
            event_object: false,
            event_object_present: false,
            live: false,
            event_spell: false,
            source_attacked: false,
        };
        let mut lowering = Lowering::default();
        lowering.host = Some(Host::EquippedCreature);
        let program = lower(&mut lowering, &condition, frame).unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::AttachedObject,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::SelectMatching { predicate: ObjectPredicate::Not(inner), .. }
                if matches!(inner.as_ref(), ObjectPredicate::ActedWith {
                    act: PairAct::CombatDamage,
                    role: PairRole::Actor,
                    ..
                })
        )));
        let inverted = ir::Condition::Not(Box::new(condition));
        assert!(lower(&mut lowering, &inverted, frame).is_err());
    }
}

#[cfg(test)]
mod snow_cast_condition_tests {
    use super::*;

    fn condition(object: ir::ObjectRef) -> ir::Condition {
        ir::Condition::ObjectMatches {
            object,
            filter: ir::ObjectFilter::State(ir::ObjectState::SnowManaOfOwnColorSpent),
        }
    }

    fn frame() -> Frame {
        Frame {
            slot: "intervening if",
            general: true,
            source: true,
            subject_is_source: false,
            step_player: false,
            event_object: true,
            event_object_present: false,
            live: false,
            event_spell: true,
            source_attacked: false,
        }
    }

    #[test]
    fn snow_cast_test_requires_the_cast_event_subject() {
        let mut lowering = Lowering::default();
        assert!(
            lower(
                &mut lowering,
                &condition(ir::ObjectRef::EventSubject),
                frame()
            )
            .is_ok()
        );
        for refused in [
            Frame {
                event_spell: false,
                ..frame()
            },
            Frame {
                event_object: false,
                ..frame()
            },
            Frame {
                general: false,
                ..frame()
            },
            Frame {
                subject_is_source: true,
                ..frame()
            },
        ] {
            assert!(
                lower(
                    &mut Lowering::default(),
                    &condition(ir::ObjectRef::EventSubject),
                    refused
                )
                .is_err()
            );
        }
        assert!(
            lower(
                &mut Lowering::default(),
                &condition(ir::ObjectRef::Source),
                frame()
            )
            .is_err()
        );
    }
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod printed_snow_spell {
    use crate::{
        AbilityKind, OracleGrammarCompiler, PermanentType, TargetSpecPredicate,
        TriggerControllerScope, TriggerEventKind, TriggerSubject, default_ruleset,
    };
    use vizier_content_magic::{CastFact, CastTest, EventRole, event_parameter};
    use vizier_rules::{CounterKind, Operation, ProgramKind, QueryKind, SpellChange, ValueType};

    const BOREAL_OUTRIDER: &str = r#"{"oracle_id":"19ef24b7-25f5-4ae2-b892-3e15ed62d299","name":"Boreal Outrider","layout":"normal","mana_cost":"{2}{G}","type_line":"Snow Creature — Elf Warrior","oracle_text":"Whenever you cast a creature spell, if {S} of any of that spell's colors was spent to cast it, that creature enters with an additional +1/+1 counter on it. ({S} is mana from a snow source.)","power":"3","toughness":"2","keywords":[],"set":"KHM","collector_number":"163"}"#;

    #[test]
    fn printed_outrider_tests_the_cast_spell_and_changes_that_spell() {
        let rules = default_ruleset().expect("ruleset");
        let compiled = OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile_json_line(BOREAL_OUTRIDER, &rules)
            .expect("printed Boreal Outrider compiles");
        assert_eq!(compiled.abilities.len(), 1);
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.kind, AbilityKind::Triggered);
        let trigger = ability.spec.trigger.as_ref().expect("cast trigger");
        assert_eq!(trigger.event, TriggerEventKind::SpellCast);
        assert_eq!(trigger.subject, TriggerSubject::Any);
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(
            trigger.object_filter,
            Some(TargetSpecPredicate::SpellType(PermanentType::Creature))
        );
        assert!(trigger.additional_events.is_empty());
        assert!(trigger.intervening_condition.is_none());

        let condition = ability.condition_program.as_ref().expect("intervening if");
        assert_eq!(condition.kind, ProgramKind::TriggerCondition);
        let spell = event_parameter(condition, EventRole::Object).expect("cast spell role");
        assert_eq!(spell.value_type, ValueType::Object);
        let test = CastTest {
            fact: CastFact::SnowManaOfOwnColorSpent,
            negated: false,
        };
        let code = condition
            .operations
            .iter()
            .find_map(|operation| {
                let Operation::ConstInt { out, value } = operation else {
                    return None;
                };
                (*value == i64::from(test.code())).then_some(*out)
            })
            .expect("typed cast test code");
        assert!(
            condition
                .operations
                .iter()
                .any(|operation| matches!(operation,
                    Operation::Query { kind: QueryKind::ObjectCastTest, inputs, out }
                        if inputs.as_slice() == [spell, code] && out.value_type == ValueType::Bool
                ))
        );
        assert!(
            condition
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::If { .. }))
        );

        let (inputs, changes) = ability
            .program
            .operations
            .iter()
            .find_map(|operation| {
                let Operation::ChangeSpell {
                    inputs,
                    next: None,
                    changes,
                } = operation
                else {
                    return None;
                };
                Some((inputs, changes))
            })
            .expect("direct change to the observed spell");
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0].value_type, ValueType::Object);
        assert!(ability.program.parameters.contains(&inputs[0]));
        if let Some(bound) = event_parameter(&ability.program, EventRole::Object) {
            assert_eq!(bound, inputs[0]);
        } else {
            assert_eq!(
                ability
                    .program
                    .parameters
                    .iter()
                    .filter(|p| p.value_type == ValueType::Object)
                    .count(),
                1
            );
        }
        assert_eq!(
            changes.as_slice(),
            [SpellChange::EntersWithCounters {
                kind: CounterKind::PlusOnePlusOne,
                count: 1,
            }]
        );
    }
}
