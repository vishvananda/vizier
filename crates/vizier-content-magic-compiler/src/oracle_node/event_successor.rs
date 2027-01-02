//! The card an event put into a graveyard or into exile, bound once for the
//! ability.
//!
//! The card is a new object (rules 400.7 and 400.7e). Each instruction that
//! reads it tests its zone as the instruction resolves, and the test covers
//! that instruction only (608.2c, 608.2h).
//!
//! A move of the card that another instruction follows is a result-bearing
//! move. The engine commits it before the next instruction, and that
//! instruction reads the new object from the arrivals of the move (rules
//! 608.2c and 400.7j).

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IntegerComparison, IntegerFunction,
    Operation, Program, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::{EventBinding, Scope};
use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::event_subject::ObservedPermanent;
use super::trigger::NodeTrigger;

/// What the program has done with the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moved {
    /// An instruction proposed a zone change that the engine has not
    /// committed, so no instruction can follow it.
    Proposed,
    /// A result-bearing move took the card. The engine commits it before the
    /// next instruction.
    Committed,
}

/// What one of two branches, of which only one ran, can have done.
const fn either(first: Option<Moved>, second: Option<Moved>) -> Option<Moved> {
    match (first, second) {
        (Some(Moved::Proposed), Some(Moved::Proposed | Moved::Committed) | None)
        | (Some(Moved::Committed) | None, Some(Moved::Proposed)) => Some(Moved::Proposed),
        (Some(Moved::Committed), Some(Moved::Committed) | None)
        | (None, Some(Moved::Committed)) => Some(Moved::Committed),
        (None, None) => None,
    }
}

/// Lower two branches of which only one runs (rule 608.2c). Each starts with
/// the card where it was before them.
pub(super) fn exclusive<T>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    first: impl FnOnce(&mut Lowering, &mut Scope) -> T,
    second: impl FnOnce(&mut Lowering, &mut Scope) -> T,
) -> (T, T) {
    let before = scope.event_card.moved;
    let first = first(lowering, scope);
    let after = scope.event_card.moved;
    scope.event_card.moved = before;
    let second = second(lowering, scope);
    scope.event_card.moved = either(after, scope.event_card.moved);
    (first, second)
}

/// One instruction sequence inside the program.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sequence {
    /// Whether an instruction follows the whole sequence.
    followed: bool,
    /// The number of results bound before the sequence.
    results: usize,
}

impl Sequence {
    pub(super) fn enter(scope: &Scope) -> Self {
        Self {
            followed: scope.event_card.followed,
            results: scope.event_card.results.len(),
        }
    }

    /// Note whether another instruction follows the one at `position`.
    pub(super) fn at(self, scope: &mut Scope, instructions: &[ir::Instruction], position: usize) {
        scope.event_card.followed = self.followed || later(instructions, position);
    }

    /// The arrivals of a move inside a block are not values after the block.
    pub(super) fn leave(self, scope: &mut Scope) {
        scope.event_card.followed = self.followed;
        if scope.emitter.depth() == 0 {
            return;
        }
        for result in scope.event_card.results.drain(self.results..) {
            scope.moved_objects.remove(&result);
            scope.transitions_after.remove(&result);
        }
    }
}

/// Whether an instruction follows this one. The instruction that tests a
/// payment is a part of the payment (rule 118.12), so its branches follow only
/// what follows it.
fn later(instructions: &[ir::Instruction], position: usize) -> bool {
    let Some((current, rest)) = instructions
        .get(position..)
        .and_then(<[ir::Instruction]>::split_first)
    else {
        return false;
    };
    // The delayed return of an Aura reads the arrival of its host itself
    // (`movement::bind_delayed_aura_move`).
    if let [next] = rest
        && super::aura_return::returns_after_host(next)
    {
        return false;
    }
    if let ir::Instruction::Effect {
        result,
        operation: ir::Operation::PayCost { .. },
    } = current
        && let Some((ir::Instruction::If { condition, .. }, after)) = rest.split_first()
    {
        let tested = if let ir::Condition::Not(inner) = condition {
            inner.as_ref()
        } else {
            condition
        };
        if matches!(tested, ir::Condition::PaymentChosen(id) if id.0 == result.0) {
            return !after.is_empty();
        }
    }
    !rest.is_empty()
}

/// An open zone test: its result, and the card as a target.
#[derive(Debug, Clone, Copy)]
struct Test {
    present: Register,
    target: Register,
    /// The owner whose library is shuffled also when the card has left.
    shuffled: Option<Register>,
}

/// The instruction shuffles the card into `owner`'s library. That library is
/// shuffled also when the card is no longer there (rule 701.24c). The result
/// is whether `target` is the card of the open zone test.
pub(super) fn shuffle_when_absent(scope: &mut Scope, target: Register, owner: Register) -> bool {
    let Some(test) = scope
        .event_card
        .open
        .as_mut()
        .filter(|test| test.target == target)
    else {
        return false;
    };
    test.shuffled = Some(owner);
    true
}

/// What one program knows about the card.
#[derive(Debug, Default)]
pub(super) struct EventCard {
    /// The parameter that receives the card, once the program needs it.
    parameter: Option<Register>,
    /// The block depth of the instruction being lowered.
    instruction: Option<usize>,
    /// The zone test open for that instruction.
    open: Option<Test>,
    /// The results of the zone tests.
    tests: Vec<Register>,
    /// Set after the first instruction that moved the card.
    moved: Option<Moved>,
    /// Whether an instruction follows the one being lowered.
    followed: bool,
    /// The results whose arrivals this module bound.
    results: Vec<u32>,
}

impl EventCard {
    /// The parameter that takes the card, once the program reads it.
    pub(super) fn parameter(&self) -> Option<Register> {
        self.parameter
    }

    pub(super) fn is_bound(&self) -> bool {
        self.parameter.is_some()
    }
}

/// The one card that the trigger's event moved: its destination, or the
/// card that was discarded.
pub(super) fn names_event_card(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::EventDestination | ir::ObjectRef::Discarded)
    )
}

/// The zone of the captured card, when `objects` names it there.
pub(super) fn card_zone(
    captured: Option<crate::AbilityZone>,
    objects: &ir::ObjectSet,
) -> Option<RegionKind> {
    let ir::ObjectSet::InZone { objects, zone } = objects else {
        return None;
    };
    if !names_event_card(objects) {
        return None;
    }
    if captured == Some(crate::AbilityZone::Graveyard) && matches!(zone, ir::EventZone::Graveyard) {
        Some(RegionKind::Graveyard)
    } else if captured == Some(crate::AbilityZone::Exile) && matches!(zone, ir::EventZone::Exile) {
        Some(RegionKind::Exile)
    } else {
        None
    }
}

/// Whether a trigger with this condition program can capture the card. The
/// program must take the controller and at most the source of the ability. An
/// object that no event role names is that source; only an observer of the
/// attached permanent supplies another one for it.
pub(super) fn keeps_capture(trigger: &NodeTrigger, condition: &vizier_rules::Program) -> bool {
    let objects = condition
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type != ValueType::Player)
        .count();
    let reads_source = !vizier_content_magic::reads_event_values(condition)
        && std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| spec.subject != crate::TriggerSubject::AttachedObject);
    !vizier_content_magic::is_departed_counter_condition(condition)
        && (objects == 0 || reads_source && objects == 1)
}

/// The parameter that receives the card, with the controller that the
/// capture contract requires beside it.
pub(super) fn parameter(scope: &mut Scope) -> Register {
    if let Some(card) = scope.event_card.parameter {
        return card;
    }
    let card = scope.emitter.parameter(ValueType::Object);
    scope.controller();
    scope.event_card.parameter = Some(card);
    card
}

/// A program that pays with the card of a death and also reads the permanent
/// that died ("exile it ... a copy of that creature") takes the permanent
/// alone and finds its card from it (rules 400.7e and 608.2h).
pub(super) fn bind_card_of_departed(scope: &mut Scope, program: &mut Program) {
    if !scope.arrival_paid
        || scope.observed_permanent != Some(ObservedPermanent::Departure)
        || scope.event_successor_zone != Some(crate::AbilityZone::Graveyard)
    {
        return;
    }
    let Some(departed) = scope.observed_object else {
        return;
    };
    // The payment tests that its card is still in the graveyard. A source
    // that the event captured is not a part of this pair.
    let source = scope.bindings.bound_source_object();
    let tested = program.operations.iter().find_map(|operation| {
        let Operation::Query {
            kind: QueryKind::ObjectInRegion,
            inputs,
            ..
        } = operation
        else {
            return None;
        };
        inputs
            .first()
            .copied()
            .filter(|object| *object != departed && Some(*object) != source)
    });
    let Some(card) = tested.filter(|card| program.parameters.contains(card)) else {
        return;
    };
    let next = super::staged_actions::next_register(program);
    let owner = Register::new(next, ValueType::Player);
    let graveyard = Register::new(next.saturating_add(1), ValueType::Region);
    program.parameters.retain(|parameter| *parameter != card);
    program
        .required_capabilities
        .extend([Capability::OwnerQuery, Capability::StateQuery]);
    program.operations.splice(
        0..0,
        [
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![departed],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: card,
                kind: QueryKind::ImmediateSuccessorInRegion,
                inputs: vec![departed, graveyard],
            },
        ],
    );
    scope.arrival_paid = false;
}

/// The card of an event that no permanent observation names. Its owner does
/// not change when it moves (rule 108.3), so a read of the owner tests no
/// zone.
pub(super) fn arrived_card(scope: &mut Scope) -> Option<Register> {
    let unnamed = scope.event_successor_zone.is_some()
        && scope.event_subject.is_none()
        && scope.observed_permanent.is_none()
        && !scope.event_is_source
        && !scope.subject_role.observes_spell();
    unnamed.then(|| parameter(scope))
}

/// Keep the card for a program that a later step runs. The reference stays
/// on this object, so that program finds nothing after the card leaves the
/// zone, also when it comes back (rules 400.7 and 603.7c).
pub(super) fn capture_for_later(scope: &mut Scope) {
    let card = parameter(scope);
    let tag = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::LastKnownReference,
        value_type: ValueType::Object,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: card,
    });
}

/// The card as a target of the current instruction. The first operand that
/// names it tests its zone and opens the block that runs while it is there.
/// A graveyard belongs to the card's owner; exile is shared.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    zone: Option<RegionKind>,
) -> Lowered<Register> {
    if let Some(test) = scope.event_card.open {
        return Ok(test.target);
    }
    // The captured card stays in its old zone's incarnation (rule 400.7).
    // The new object of a committed move is read by the result of that move.
    if scope.event_card.moved == Some(Moved::Committed) {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Binding("event card after its committed move"),
        ));
    }
    // The test must enclose the whole instruction, not a part of it.
    if scope.event_card.instruction != Some(scope.emitter.depth()) {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("event card outside an instruction that tests its moment"),
        ));
    }
    let card = parameter(scope);
    let owner = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::OwnerQuery);
    scope.emitter.push(Operation::Query {
        out: owner,
        kind: QueryKind::ObjectOwner,
        inputs: vec![card],
    });
    let present = if let Some(kind) = zone {
        in_region(scope, card, kind, owner)
    } else {
        // "That card" of an event with two destinations: it is in the
        // graveyard or in exile. Two tests and two selections state it.
        let first = in_region(scope, card, RegionKind::Graveyard, owner);
        let second = in_region(scope, card, RegionKind::Exile, owner);
        either_of(scope, first, second)
    };
    scope.emitter.open_block();
    let target = super::objects::as_target(scope, card);
    scope.graveyard_successor = EventBinding::Read { target, owner };
    scope.event_card.tests.push(present);
    scope.event_card.open = Some(Test {
        present,
        target,
        shuffled: None,
    });
    Ok(target)
}

/// Whether the card is in the region of this kind.
fn in_region(scope: &mut Scope, card: Register, kind: RegionKind, owner: Register) -> Register {
    let region_owner = matches!(kind, RegionKind::Graveyard).then_some(owner);
    let zone = super::movement::resolve_region(scope, kind, region_owner);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: present,
        kind: QueryKind::ObjectInRegion,
        inputs: vec![card, zone],
    });
    present
}

/// Whether one of two Boolean values is true.
fn either_of(scope: &mut Scope, first: Register, second: Register) -> Register {
    let one = scope.emitter.register(ValueType::Int);
    scope
        .emitter
        .push(Operation::ConstInt { out: one, value: 1 });
    let zero = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::ConstInt {
        out: zero,
        value: 0,
    });
    let mut chosen = zero;
    for condition in [second, first] {
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::IntegerFunction {
            out,
            function: IntegerFunction::Choose,
            inputs: vec![condition, one, chosen],
        });
        chosen = out;
    }
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: present,
        left: chosen,
        right: one,
        comparison: IntegerComparison::Equal,
    });
    present
}

/// Lower one operation. A zone test that it opens ends with it.
pub(super) fn instruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    lower: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<()> {
    if scope.event_card.instruction.is_some() {
        return lower(lowering, scope);
    }
    if scope.event_card.followed
        && scope.event_card.moved.is_none()
        && let Some(movement) = plain_move(scope, operation)
    {
        return commit_move(lowering, scope, operation, movement);
    }
    scope.event_card.instruction = Some(scope.emitter.depth());
    let lowered = lower(lowering, scope);
    scope.event_card.instruction = None;
    if let Some(test) = scope.event_card.open.take() {
        let then_operations = scope.emitter.close_block();
        // Another effect on the card changes no zone, and nothing waits for
        // it. `ordered` without tests reports only a change.
        if moves_at_once(operation, &then_operations) {
        } else if matches!(operation, ir::Operation::Move { .. })
            || ordered(&then_operations, &[], false) == Some(true)
        {
            scope.event_card.moved = Some(Moved::Proposed);
        }
        let else_operations = if let Some(owner) = test.shuffled {
            scope.emitter.open_block();
            super::operation::apply(scope, ActionKind::ShuffleLibrary, vec![owner], 1);
            scope.emitter.close_block()
        } else {
            Vec::new()
        };
        scope.emitter.push(Operation::If {
            condition: test.present,
            then_operations,
            else_operations,
        });
    }
    lowered
}

/// Lower the branches of an operation that reads no card itself, a clash:
/// each instruction under it tests the card's zone for itself.
pub(super) fn branches<T>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    lower: impl FnOnce(&mut Lowering, &mut Scope) -> T,
) -> T {
    if scope.event_card.open.is_some() {
        return lower(lowering, scope);
    }
    let outer = scope.event_card.instruction.take();
    let lowered = lower(lowering, scope);
    scope.event_card.instruction = outer;
    lowered
}

/// Lower an `if` whose condition reads the card, "return that card if it's a
/// Samurai card". One zone test covers the condition and the instructions
/// under it: with the card gone, nothing happens (rule 608.2h). An
/// `otherwise` branch would run then, so it keeps its own tests.
pub(super) fn guarded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
    otherwise: &ir::Program,
    lower: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<()> {
    if scope.event_card.instruction.is_some()
        || !otherwise.instructions.is_empty()
        || !tests_the_card(condition)
    {
        return lower(lowering, scope);
    }
    scope.event_card.instruction = Some(scope.emitter.depth());
    let lowered = lower(lowering, scope);
    scope.event_card.instruction = None;
    if let Some(test) = scope.event_card.open.take() {
        let then_operations = scope.emitter.close_block();
        if ordered(&then_operations, &[], false) == Some(true) {
            scope.event_card.moved = Some(Moved::Proposed);
        }
        scope.emitter.push(Operation::If {
            condition: test.present,
            then_operations,
            else_operations: Vec::new(),
        });
    }
    lowered
}

/// Whether the condition asks what the card of the event is.
fn tests_the_card(condition: &ir::Condition) -> bool {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Query { objects, index: 0 },
        ..
    } = condition
    else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::InZone { objects, .. } if names_event_card(objects)
    )
}

/// Whether `operations` move the card into its owner's library with actions,
/// which the engine performs as the program reaches them. No proposal stays
/// open, so a later instruction follows the move (rule 608.2c).
fn moves_at_once(operation: &ir::Operation, operations: &[Operation]) -> bool {
    matches!(
        operation,
        ir::Operation::Move {
            destination: ir::MovementDestination::Library { .. },
            ..
        }
    ) && operations.iter().all(|one| {
        matches!(
            one,
            Operation::ApplyAction {
                kind: ActionKind::PlaceTargetAtLibraryBottom
                    | ActionKind::PlaceTargetInLibraryFromTop
                    | ActionKind::ShuffleLibrary,
                ..
            }
        ) || vizier_rules::choice_prefix::read_only(one)
    })
}

/// A move of the card that the result-bearing move proposal can express.
#[derive(Clone, Copy)]
struct PlainMove<'a> {
    /// The zone that the event put the card into.
    from: RegionKind,
    to: Arrival<'a>,
}

#[derive(Clone, Copy)]
enum Arrival<'a> {
    Exile,
    Hand,
    Graveyard,
    Battlefield {
        controller: &'a ir::EntryController,
        tapped: bool,
        counter: Option<&'a (oracle_ir::counter::CounterKind, ir::Expr)>,
    },
}

/// The zone of the card that `objects` names, alone.
fn card_of(scope: &Scope, objects: &ir::ObjectSet) -> Option<RegionKind> {
    if let ir::ObjectSet::One(ir::ObjectRef::Query {
        objects: named,
        index: 0,
    }) = objects
    {
        return card_zone(scope.event_successor_zone, named);
    }
    card_zone(scope.event_successor_zone, objects)
}

/// `None` is a move with a change that only its own action makes.
fn plain_move<'a>(scope: &Scope, operation: &'a ir::Operation) -> Option<PlainMove<'a>> {
    let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    let from = card_of(scope, objects)?;
    let to = match destination {
        ir::MovementDestination::Exile {
            visibility,
            arrival,
        } => (matches!(visibility, ir::ExileVisibility::FaceUp)
            && arrival.counters.is_empty()
            && arrival.states.is_empty())
        .then_some(Arrival::Exile)?,
        ir::MovementDestination::OwnersHand(arrival) => {
            (arrival.counters.is_empty() && arrival.states.is_empty()).then_some(Arrival::Hand)?
        }
        ir::MovementDestination::OwnersGraveyard(arrival) => (arrival.counters.is_empty()
            && arrival.states.is_empty())
        .then_some(Arrival::Graveyard)?,
        ir::MovementDestination::Battlefield {
            controller,
            arrival,
        } => {
            if arrival.controller.is_some() || !arrival.states.is_empty() {
                return None;
            }
            let counter = match arrival.counters.as_slice() {
                [] => None,
                [counter] => Some(counter),
                [_, _, ..] => return None,
            };
            // An entry with counters names the owner or the controller of
            // the ability, and no other player.
            let entry_player = matches!(
                controller,
                ir::EntryController::Owner
                    | ir::EntryController::Player(ir::PlayerRef::AbilityController)
            );
            if counter.is_some() && !entry_player {
                return None;
            }
            Arrival::Battlefield {
                controller,
                tapped: arrival.tapped,
                counter,
            }
        }
        ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => return None,
    };
    Some(PlainMove { from, to })
}

/// Move the card with a move that reports its result. The move takes the card
/// only while it is in the zone the event put it into; an empty set moves
/// nothing (rules 400.7 and 609.3). The work is constant.
fn commit_move(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    movement: PlainMove<'_>,
) -> Lowered<()> {
    let card = parameter(scope);
    let owner = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::OwnerQuery);
    scope.emitter.push(Operation::Query {
        out: owner,
        kind: QueryKind::ObjectOwner,
        inputs: vec![card],
    });
    let region_owner = matches!(movement.from, RegionKind::Graveyard).then_some(owner);
    let zone = super::movement::resolve_region(scope, movement.from, region_owner);
    let single = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: single,
        input: card,
    });
    let present = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: present,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![single, zone],
        maximum: 1,
    });
    let (kind, region_owner) = match movement.to {
        Arrival::Exile => (RegionKind::Exile, None),
        Arrival::Hand => (RegionKind::Hand, Some(owner)),
        Arrival::Graveyard => (RegionKind::Graveyard, Some(owner)),
        Arrival::Battlefield { .. } => (RegionKind::Battlefield, None),
    };
    let region = super::movement::resolve_region(scope, kind, region_owner);
    // The player, the number of counters and the entry state are read before
    // the move (rule 608.2h).
    let mut owners_control = matches!(movement.to, Arrival::Hand | Arrival::Graveyard);
    let mut controller = None;
    let mut tapped = false;
    let mut counter = None;
    if let Arrival::Battlefield {
        controller: entry,
        tapped: enters_tapped,
        counter: printed,
    } = movement.to
    {
        match entry {
            ir::EntryController::Owner => owners_control = true,
            ir::EntryController::Player(player) => {
                controller = Some(lowering.field("controller", |lowering| {
                    super::players::lower_player(lowering, scope, player)
                })?);
            }
        }
        tapped = enters_tapped;
        if let Some((counter_kind, amount)) = printed {
            let counter_kind = super::vocabulary::counter_kind(lowering, counter_kind)?;
            let amount = super::values::nonnegative(lowering, scope, amount)?;
            let tag = scope.emitter.constant(counter_kind.runtime_tag());
            counter = Some([tag, amount]);
        }
    }
    let controller = match controller {
        Some(player) => player,
        None if owners_control => owner,
        None => scope.controller(),
    };
    let owners_control = owners_control.then(|| constant_bool(scope, true));
    let tapped = tapped.then(|| constant_bool(scope, true));
    let Some((mut moves, arrivals)) =
        scope
            .emitter
            .move_arrivals(present, region, controller, owners_control)
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("event card move receipt"),
        ));
    };
    for step in &mut moves {
        if let Operation::ProposeEventWithResult { inputs, .. } = step {
            if let Some(tapped) = tapped
                && let Some(flag) = inputs.last_mut()
            {
                *flag = tapped;
            }
            inputs.extend(counter.into_iter().flatten());
        }
    }
    for step in moves {
        scope.emitter.push(step);
    }
    if let Some(result) = scope.result.filter(|result| *result != u32::MAX) {
        scope.moved_objects.insert(result, (arrivals, kind));
        scope.transitions_after.insert(result, (arrivals, 1));
        scope.event_card.results.push(result);
    }
    scope.event_card.moved = Some(Moved::Committed);
    Ok(())
}

fn constant_bool(scope: &mut Scope, value: bool) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool { out, value });
    out
}

/// Refuse an instruction that would follow a zone change which the engine
/// commits only when the program ends (rule 608.2c).
pub(super) fn check_after_move(
    lowering: &mut Lowering,
    scope: &Scope,
    current: &ir::Instruction,
    position: usize,
) -> Lowered<()> {
    if scope.event_card.moved != Some(Moved::Proposed) {
        return Ok(());
    }
    Err(lowering.at(PathStep::Index(position), |lowering| {
        lowering.refuse(
            "Instruction",
            current,
            NodeCapability::Engine("instruction after an uncommitted move"),
        )
    }))
}

/// Refuse a program whose zone test cannot see a change that an earlier
/// instruction proposed. The walk reads each operation once.
pub(super) fn check_order(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
) -> Lowered<()> {
    // A delayed program would receive the arrivals of the committed move
    // among its captures, which `ActionKind::ScheduleProgram` cannot carry.
    // The engine leaves a set out of what a delayed triggered ability, such
    // as a reflexive one, takes.
    if scope.event_card.moved == Some(Moved::Committed) && schedules(scope.emitter.effects()) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("delayed program after a committed move"),
        ));
    }
    if scope.event_card.tests.is_empty()
        || ordered(scope.emitter.effects(), &scope.event_card.tests, false).is_some()
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Program",
        program,
        NodeCapability::Engine("zone test after an uncommitted zone change"),
    ))
}

/// Whether any of `operations` creates a delayed program.
fn schedules<'a>(operations: impl IntoIterator<Item = &'a Operation>) -> bool {
    operations.into_iter().any(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            schedules(then_operations) || schedules(else_operations)
        } else if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. } = operation
        {
            schedules(operations)
        } else {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram
                        | ActionKind::ScheduleCancellableProgram
                        | ActionKind::ProgramForObjectControllerSchedule,
                    ..
                }
            )
        }
    })
}

/// Whether a zone change is proposed after `operations`, given whether one
/// was proposed before them. `None` if a zone test follows one.
fn ordered<'a>(
    operations: impl IntoIterator<Item = &'a Operation>,
    tests: &[Register],
    mut changed: bool,
) -> Option<bool> {
    for operation in operations {
        match operation {
            Operation::If {
                condition,
                then_operations,
                else_operations,
            } => {
                if changed && tests.contains(condition) {
                    return None;
                }
                let then_changed = ordered(then_operations, tests, changed)?;
                let else_changed = ordered(else_operations, tests, changed)?;
                changed = then_changed || else_changed;
            }
            Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
                changed = ordered(operations, tests, changed)?;
            }
            Operation::ProposeEvent { kind, .. }
            | Operation::ProposeEventWithResult { kind, .. } => {
                changed |= moves_cards(*kind);
            }
            Operation::ApplyAction { kind, .. } => {
                changed |= !matches!(
                    kind,
                    ActionKind::CreateContinuousEffect
                        | ActionKind::CreateRuleEffect
                        | ActionKind::ScheduleProgram
                        // A clash moves only the top cards of libraries.
                        | ActionKind::Clash
                );
            }
            Operation::ProposeZoneMoveThen { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. } => changed = true,
            Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstSubtype { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::AsObjectSet { .. }
            | Operation::AsTarget { .. }
            | Operation::ValidateTarget { .. }
            | Operation::Capture { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::Choose { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. }
            | Operation::Return
            | Operation::Fail { .. } => {}
        }
    }
    Some(changed)
}

/// Whether a proposal of this kind can move a card into or out of a
/// graveyard or exile.
fn moves_cards(kind: ProposalKind) -> bool {
    match kind {
        ProposalKind::ZoneMove | ProposalKind::Discard | ProposalKind::DestroyObjects => true,
        ProposalKind::Damage
        | ProposalKind::LifeChange
        | ProposalKind::Draw
        | ProposalKind::CounterChange
        | ProposalKind::CreateToken
        | ProposalKind::CreateTokenCopy
        | ProposalKind::TapState
        | ProposalKind::Reveal
        | ProposalKind::RecordChosenValue => false,
    }
}
