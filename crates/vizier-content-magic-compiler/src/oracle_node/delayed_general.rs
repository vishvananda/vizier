//! The one lowering for a delayed trigger that waits for a step (603.7).
//!
//! The body is lowered by the ordinary operation owners. It can name one
//! object of the creator (its source, a target or the object of its event),
//! or the card that the creator's event put into a graveyard or into exile.
//! The trigger captures that object when it is created, or reads its own
//! source where the catalog holds that schema (603.7e). Each reference stays
//! on the old object after a move, so the body does nothing to a new one
//! (400.7, 603.7c).
//!
//! The place of the instruction does not matter. It can stand before or after
//! other instructions and in an optional or conditional part. A mode has no
//! linked ability of its own: the modes of one ability share its linked
//! payload, so only modes with equal payloads can create triggers.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::choice_prefix::writes_its_captures;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, ScheduleBoundaryKind,
    ScheduleStep, ValueType,
};

use super::super::bindings::{Bindings, Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::delayed_captures::Reference;
use super::super::event_subject::{self, ObservedPermanent};
use super::super::trigger::NodeTrigger;

/// What the creating trigger proves to a recipient of its delayed trigger.
/// The linked capture schema admits only these events for the creator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::oracle_node) enum Parent {
    /// Not a trigger, or an event without a proved linked schema.
    #[default]
    Unproved,
    /// The source attacks, blocks, enters or deals damage. It is the event
    /// subject.
    SourceEvent,
    /// The source attacks or blocks, in one trigger. The catalog already
    /// holds a schema without captures for a source and controller payload.
    AttackOrBlock,
    /// A step or phase begins.
    StepEvent,
    /// An event of the trigger can move the source, so "it" or "this card"
    /// can mean the object that the source became (rule 400.7e).
    SourceMayLeave,
}

impl Parent {
    pub(in crate::oracle_node) fn of(trigger: &NodeTrigger) -> Self {
        use crate::{AbilityZone, TriggerEventKind as Event, TriggerSubject as Subject};
        let spec = &trigger.spec;
        let leaves = |spec: &crate::TriggerSpec| {
            spec.event == Event::ZoneChange
                && matches!(spec.subject, Subject::Source | Subject::SourceOrMatching)
                && spec.to_zone != Some(AbilityZone::Battlefield)
        };
        if std::iter::once(spec)
            .chain(&trigger.alternatives)
            .any(leaves)
        {
            return Self::SourceMayLeave;
        }
        let alone = spec.additional_events.is_empty();
        // "Deals damage" states an empty capture list. Without a damaged
        // object, "it" can only be the dealer.
        let deals = alone && spec.event == Event::Damage && spec.object_filter.is_none();
        let captures = trigger.captures.as_ref().is_some_and(|captures| {
            !(captures.is_empty() && deals && spec.subject == Subject::Source)
        });
        if !trigger.alternatives.is_empty() || captures {
            return Self::Unproved;
        }
        let attacks = spec.event == Event::AttackersDeclared;
        let either = attacks && spec.additional_events == [Event::BecomesBlocking];
        let blocks = alone && spec.event == Event::BecomesBlocking;
        let enters = alone
            && spec.event == Event::ZoneChange
            && spec.from_zone.is_none()
            && spec.to_zone == Some(AbilityZone::Battlefield);
        if spec.subject == Subject::Source && either {
            Self::AttackOrBlock
        } else if spec.subject == Subject::Source && (attacks && alone || blocks || enters || deals)
        {
            Self::SourceEvent
        } else if alone
            && spec.event == Event::StepOrPhase
            && spec.step.is_some()
            && matches!(spec.subject, Subject::Source | Subject::Any)
        {
            Self::StepEvent
        } else {
            Self::Unproved
        }
    }

    fn source_is_subject(self) -> bool {
        matches!(self, Self::SourceEvent | Self::AttackOrBlock)
    }
}

/// The engine boundary of a printed step, or `None` when the engine has no
/// schedule for that step, player or window. Every schedule fires as the
/// step begins, so a step that has begun is not used (603.7a, 511.2, 513.2).
pub(super) fn boundary(operation: &ir::Operation) -> Option<ScheduleBoundaryKind> {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start,
        expires,
        intervening_if: None,
        ..
    } = operation
    else {
        return None;
    };
    // Of the schedules that state a duration, only that of a main phase
    // exists.
    let this_turn = match expires {
        None => false,
        Some(ir::Duration::EndOfTurn) => true,
        Some(_) => return None,
    };
    let ir::EventSpec::Turn { players, point } = event.as_ref() else {
        return None;
    };
    let step = match point {
        ir::TurnPoint::UpkeepBegins => ScheduleStep::Upkeep,
        ir::TurnPoint::DrawStepBegins => ScheduleStep::Draw,
        ir::TurnPoint::CombatEnds => ScheduleStep::EndOfCombat,
        ir::TurnPoint::EndStepBegins => ScheduleStep::End,
        ir::TurnPoint::CleanupStepBegins => ScheduleStep::Cleanup,
        ir::TurnPoint::MainPhaseBegins if this_turn => ScheduleStep::ThisTurnMainPhase,
        ir::TurnPoint::MainPhaseBegins
        | ir::TurnPoint::FirstMainPhaseBegins
        | ir::TurnPoint::SecondMainPhaseBegins
        | ir::TurnPoint::PostcombatMainPhaseBegins
        | ir::TurnPoint::CombatBegins
        | ir::TurnPoint::DeclareAttackersStepBegins
        | ir::TurnPoint::ExtraTurnBegins => return None,
    };
    if this_turn != (step == ScheduleStep::ThisTurnMainPhase) {
        return None;
    }
    let own = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let next_turn = match start {
        ir::DelayedStart::Immediately => false,
        ir::DelayedStart::NextTurn => true,
        // "That turn" waits for the granted turn to begin, and the engine
        // waits so for its end step only.
        ir::DelayedStart::ExtraTurn(_) => {
            return (step == ScheduleStep::End && (own || matches!(players, ir::PlayerSet::All)))
                .then(|| ScheduleBoundaryKind::any(ScheduleStep::ThatTurnEnd));
        }
        ir::DelayedStart::PlayersNextTurn(ir::PlayerRef::AbilityController) => {
            return (step == ScheduleStep::End && (own || matches!(players, ir::PlayerSet::All)))
                .then(|| ScheduleBoundaryKind::controller(ScheduleStep::NextTurnEnd));
        }
        ir::DelayedStart::PlayersNextTurn(_) => return None,
    };
    // An upkeep schedule already waits for a later turn than its creation.
    // No other step can express "of the next turn".
    if next_turn && !(step == ScheduleStep::Upkeep && matches!(players, ir::PlayerSet::All)) {
        return None;
    }
    if matches!(players, ir::PlayerSet::All) {
        Some(ScheduleBoundaryKind::any(step))
    } else if own {
        Some(ScheduleBoundaryKind::controller(step))
    } else {
        None
    }
}

/// The engine gap of a schedule that waits for a later turn, or has a
/// condition.
fn missing_schedule(operation: &ir::Operation) -> &'static str {
    let ir::Operation::CreateDelayedTrigger { event, .. } = operation else {
        return "delayed trigger operands";
    };
    if matches!(event.as_ref(), ir::EventSpec::Turn { .. }) {
        "schedule at that step or turn"
    } else {
        "delayed trigger that waits for an event"
    }
}

/// The engine gap of a creator that cannot hold a linked payload.
fn frame_gap(scope: &Scope) -> Option<&'static str> {
    // A mode of a spell or of a trigger is a resolution of its own ability.
    if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
        Some("delayed trigger of a mode")
    } else if scope.scheduled.is_some() {
        Some("second linked payload")
    } else if scope.loop_player.is_some() {
        Some("delayed trigger for each player")
    } else {
        None
    }
}

/// "You may return that card ... at the beginning of the next end step": the
/// delayed ability asks as it resolves (rule 603.7), so its program holds the
/// question and no whole ability does.
fn body_extent(body: &ir::Program, stated: Extent) -> Extent {
    if matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            ..
        }]
    ) {
        Extent::Branch
    } else {
        stated
    }
}

/// Facts that cannot be carried into a separately scheduled ability.
fn has_unbound_facts(later: &Scope) -> bool {
    later.optional_resolution
        || later.payment.is_some()
        || later.object_choice.is_some()
        || later.number_choice.is_some()
        || later.choice.is_some()
        || later.vote.is_some()
        || later.scheduled.is_some()
        || !later.continuous_grants.is_empty()
        || later.controller_sacrifice.is_some()
        || later.instruction_library.is_some()
        || later.mana_restriction.is_some()
        || later.cast_spell.is_some()
        || later.spell_payment.is_some()
        || later.resolution_keyword.is_some()
}

/// Whether a scheduled payload that reads creator values captures the source.
fn creator_capture(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (body, program): (&ir::Program, &Program),
    (reference, awaits, unbound_facts): (Option<Reference>, bool, bool),
    (controller, tokens): (Option<Register>, usize),
) -> Lowered<bool> {
    let beside_source = reference.and_then(Reference::beside_source);
    lowering.field("body", |lowering| {
        super::super::frame::ordered(lowering, body, program)
    })?;
    let inputs = if beside_source.is_some() {
        Inputs::beside_source(program, controller, tokens)
    } else {
        Inputs::of(program, controller, tokens)
    };
    let refusal = if unbound_facts {
        Some("delayed trigger body with a whole-ability decision")
    } else if program
        .operations
        .iter()
        .all(|operation| matches!(operation, Operation::Return))
    {
        Some("delayed trigger body of this effect")
    } else if inputs.is_none() {
        Some("delayed trigger body that reads several creator objects or values")
    } else {
        None
    };
    if let Some(refusal) = refusal {
        return Err(lowering.refuse("Program", body, NodeCapability::Engine(refusal)));
    }
    let asks = program
        .required_capabilities
        .contains(&Capability::PlayerDecision)
        && !asks_only_coin_calls(program)
        || program
            .required_capabilities
            .contains(&Capability::CostPayment)
            && !pays_as_required(&program.operations);
    if asks {
        let gap = NodeCapability::Engine("delayed trigger body with a decision or payment");
        lowering.field("body", |lowering| {
            super::super::frame::delayed_waits(lowering, body, program, awaits, gap)
        })?;
    }
    // A creating trigger that reads an event value captures it, and the
    // linked schema admits no such trigger.
    // The ability, its source and its token definitions are not values
    // of the event.
    let own = [
        scope.bindings.bound_controller(),
        scope.bindings.bound_source_object(),
        // The members of the event stay with this ability.
        scope
            .event_members
            .and_then(super::super::event_members::Members::input),
    ];
    let reads_event = scope.resolution == Resolution::Triggered
        && scope.emitter.parameters().iter().any(|parameter| {
            !matches!(
                parameter.value_type,
                ValueType::Target | ValueType::Ability | ValueType::Definition
            ) && !own.contains(&Some(*parameter))
        });
    if reads_event {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger after an event value"),
        ));
    }
    Ok(match inputs {
        Some(Inputs::Source) => true,
        // The linked schema reads this pair after an attack or block as
        // a schedule without captures. The payload binds its source.
        Some(Inputs::SourceThenController) => {
            reference.is_some_and(Reference::is_named)
                || scope.schedule_parent != Parent::AttackOrBlock
        }
        Some(Inputs::Unnamed) | None => false,
    })
}

/// A scheduled copy of the object that left keeps its predecessor.
fn capture_departed_copy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    // The payload reads the source alone and states no other fact.
    plain: bool,
) -> Lowered<()> {
    use vizier_content_magic::SCHEDULED_PREDECESSOR_CAPTURE;
    use vizier_rules::{CaptureKind, CaptureSpec};

    if !plain || !scope.emitter.has_no_captures() || !scope.emitter.nothing_precedes() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("scheduled copy beside other captured facts"),
        ));
    }
    scope.observed_permanent = Some(ObservedPermanent::Departure);
    let value = event_subject::observed_object(scope).ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("departed object for a scheduled copy"),
        )
    })?;
    scope.emitter.capture(CaptureSpec {
        tag: SCHEDULED_PREDECESSOR_CAPTURE,
        kind: CaptureKind::LastKnownReference,
        value_type: ValueType::Object,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: SCHEDULED_PREDECESSOR_CAPTURE,
        value,
    });
    Ok(())
}

/// Lower the body in its own scope and schedule it. The work is one walk of
/// the body and of its program.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    token_body: bool,
) -> Lowered<()> {
    let named = turn_player::of(operation);
    let stated = named.map(|(_, player)| turn_player::in_their_turn(body, player));
    let body = stated.as_ref().unwrap_or(body);
    let Some(boundary) = named
        .map(|(boundary, _)| boundary)
        .or_else(|| boundary(operation))
    else {
        // The ordinary observer of the event takes a delayed trigger that no
        // schedule states.
        if matches!(
            operation,
            ir::Operation::CreateDelayedTrigger {
                start: ir::DelayedStart::Immediately,
                ..
            }
        ) {
            return super::created_trigger::waiting(lowering, scope, operation);
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(missing_schedule(operation)),
        ));
    };
    // A watcher of the step keeps what a schedule of it cannot.
    if scope.resolution == Resolution::Triggered
        && named.is_none()
        && super::super::held_target::needs_record(scope, body)
    {
        return super::created_trigger::waiting(lowering, scope, operation);
    }
    if (scope.resolution == Resolution::Spell || scope.spell_mode)
        && scope.loop_player.is_none()
        && named.is_none()
        && let Some(result) = players::lower(lowering, scope, operation, body, boundary)
    {
        return result;
    }
    if let Some(gap) = frame_gap(scope) {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
    }
    let end_step = boundary == ScheduleBoundaryKind::any(ScheduleStep::End);
    // Draw and token programs bind their own operands. A token recipe
    // can additionally read a predecessor, checked after lowering below.
    let held = super::next_upkeep_draw(operation) || end_step && token_body;
    // A spell's source is the spell, which no later step can name. A cost
    // can move the source of an activated ability before the trigger exists,
    // and an activated body does not tell which object "it" then means.
    let names_source = !held
        && (scope.resolution == Resolution::Triggered
            || scope.resolution == Resolution::Activated && scope.activated_source_stays)
        && scope.schedule_parent != Parent::SourceMayLeave
        && scope.bindings.has_source();
    // A copy of the object that left must bind its predecessor, even when
    // the creator also has access to the card it became. The copy and all
    // its entry operands read the same information (603.10a, 608.2h).
    let departure_copy = end_step
        && token_body
        && scope.resolution == Resolution::Triggered
        && (scope.observed_permanent == Some(ObservedPermanent::Departure)
            || scope.schedule_parent == Parent::SourceMayLeave && scope.bindings.source_departed())
        && body.instructions.iter().any(|instruction| {
            matches!(instruction, ir::Instruction::Effect {
                operation: ir::Operation::CreateTokens { tokens, .. }, ..
            } if tokens.iter().any(|token| matches!(token.recipe,
                ir::TokenRecipe::Copy { object: ir::ObjectRef::EventSubject, .. })))
        });
    let mut later = Scope {
        resolution: Resolution::Triggered,
        observed_permanent: departure_copy.then_some(ObservedPermanent::Departure),
        delayed_boundary_payload: end_step,
        bindings: if names_source {
            Bindings::with_captured_source()
        } else {
            Bindings::default()
        },
        scheduled_source_subject: names_source && scope.schedule_parent.source_is_subject(),
        scheduled_departure: !departure_copy
            && scope.event_is_source
            && scope.bindings.source_departed(),
        delayed_captured: names_source,
        event_successor_zone: scope.event_successor_zone,
        outer_moves: scope
            .transitions_after
            .keys()
            .chain(&scope.transition_producers)
            .chain(scope.receipts.keys())
            .copied()
            .gather(),
        ..Scope::default()
    };
    later.emitter.begin_body();
    later.extent = body_extent(body, later.extent);
    let counts_arrivals = token_body
        && scope.resolution == Resolution::Spell
        && super::super::kept_number::hand_count(scope, &mut later, body);
    let reference = if held || counts_arrivals {
        None
    } else {
        Some(Reference::bind(lowering, scope, &mut later, body)?)
    };
    lowering.field("body", |lowering| {
        super::super::body::lower_program(lowering, &mut later, body)?;
        super::super::event_successor::check_order(lowering, &later, body)
    })?;
    // These facts belong to a whole ability. A scheduled program cannot
    // carry them, so the body would lose a decision or a step.
    let unbound_facts = has_unbound_facts(&later);
    let granted = std::mem::take(&mut later.keywords);
    // The names of the actions of the body are a fact of the card.
    scope.keyword_actions.append(&mut later.keyword_actions);
    let controller = later.bindings.bound_controller();
    let names_card = later.event_card.is_bound();
    // Token definitions belong to the delayed ability that executes their
    // proposal, rather than to the ability registering it.
    let tokens = std::mem::take(&mut later.tokens);
    let continuous = std::mem::take(&mut later.continuous);
    let awaits = later.emitter.awaits_cursor();
    let mut program = later.emitter.finish(ProgramKind::TriggerResolution);
    let beside_source = reference.and_then(Reference::beside_source);
    if names_card {
        // A branch can hold the capture and the registration only as the
        // last step of the resolution.
        let linear = scope.extent != Extent::Branch || scope.final_step;
        let bound = !unbound_facts
            && continuous.is_empty()
            && tokens.is_empty()
            && Inputs::of(&program, controller, 0).is_some()
            && !program
                .required_capabilities
                .contains(&Capability::CostPayment);
        if !linear || !bound {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine(if linear {
                    "delayed trigger of an event card with this body"
                } else {
                    "delayed trigger of an event card after other effects"
                }),
            ));
        }
        lowering.field("body", |lowering| {
            super::super::frame::ordered(lowering, body, &program)
        })?;
        if program
            .required_capabilities
            .contains(&Capability::PlayerDecision)
        {
            let gap = NodeCapability::Engine("delayed trigger body with a decision or payment");
            lowering.field("body", |lowering| {
                super::super::frame::delayed_waits(lowering, body, &program, awaits, gap)
            })?;
        }
        super::super::event_successor::capture_for_later(scope);
        register_keywords(scope, granted);
        let step = crate::TriggerStep::from(boundary.step);
        scope.scheduled = Some(Box::new(super::super::group::scheduled_part(step, program)));
        if let Some((_, player)) = named {
            turn_player::capture(lowering, scope, operation, player)?;
        }
        register(scope, boundary);
        return Ok(());
    }
    if departure_copy {
        let plain = !unbound_facts
            && continuous.is_empty()
            && program.captures.is_empty()
            && later.observed_object.is_some()
            && Inputs::of(&program, controller, tokens.len()) == Some(Inputs::Source);
        capture_departed_copy(lowering, scope, operation, plain)?;
    }
    if counts_arrivals
        && (unbound_facts
            || tokens.len() != 1
            || !continuous.is_empty()
            || !vizier_content_magic::scheduled_count::payload(&program))
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("delayed arrival count with unbound inputs"),
        ));
    }
    let established = counts_arrivals
        || super::next_upkeep_draw(operation)
        || end_step && token_body && !tokens.is_empty()
        || end_step && program == vizier_content_magic::opponent_control_program::program();
    if counts_arrivals || !established {
        register_keywords(scope, granted);
    }
    let captures_source = if established {
        false
    } else {
        creator_capture(
            lowering,
            scope,
            operation,
            (body, &program),
            (reference, awaits, unbound_facts),
            (controller, tokens.len()),
        )?
    };
    let program_reads_players_only = program
        .parameters
        .iter()
        .all(|parameter| parameter.value_type == ValueType::Player);
    if let Some(reference) = reference.filter(|_| captures_source) {
        reference.capture(lowering, scope, operation, !continuous.is_empty())?;
    } else if !established
        && !scope.emitter.has_no_captures()
        // The engine gives no capture of the creator to a payload that reads
        // players only (rule 603.7c).
        && !program_reads_players_only
    {
        // Without its own capture the registration would take the values of
        // the continuous effects.
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger after a captured value"),
        ));
    }
    // A role on one parameter makes the other object parameter the source.
    if let Some(parameter) = beside_source {
        vizier_content_magic::tag_event_parameter(
            &mut program,
            vizier_content_magic::EventRole::Object,
            parameter,
        );
    }
    let condition = super::super::delayed_presence::attach(lowering, scope, |result| {
        captures_source && reference.is_some_and(|reference| reference.holds(result))
    })?;
    let step = crate::TriggerStep::from(boundary.step);
    let mut scheduled = super::super::group::scheduled_part(step, program);
    if let super::super::frame::NodeAbility::Triggered(child) = &mut scheduled.ability {
        child.body.tokens = tokens;
        child.condition = condition;
    }
    keep_continuous(lowering, scope, operation, continuous)?;
    scope.scheduled = Some(Box::new(scheduled));
    if let Some((_, player)) = named {
        turn_player::capture(lowering, scope, operation, player)?;
    }
    register(scope, boundary);
    Ok(())
}

/// The keywords that the body grants are a fact of the card too, which the
/// catalog registers.
fn register_keywords(scope: &mut Scope, granted: Vec<crate::GrantedKeyword>) {
    for keyword in granted {
        if !scope.keywords.contains(&keyword) {
            scope.keywords.push(keyword);
        }
    }
}

/// Keep the continuous programs of the payload. The linked payload writes its
/// captures at the scheduled boundary, and its continuous programs are indexed
/// under the primary ability.
fn keep_continuous(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    continuous: Vec<Program>,
) -> Lowered<()> {
    for contribution in continuous {
        for capture in &contribution.captures {
            if !scope.emitter.capture_available(capture.tag) {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("delayed control effect beside another capture"),
                ));
            }
            scope.emitter.capture(*capture);
        }
        scope.continuous.push(contribution);
    }
    Ok(())
}

/// Whether the only decisions of a delayed body are the calls of its coins
/// (rule 705.2), and the body can be rebuilt at each of them.
fn asks_only_coin_calls(program: &Program) -> bool {
    let mut calls = Vec::new();
    let mut asked = Vec::new();
    let mut pending = vec![program.operations.as_slice()];
    while let Some(operations) = pending.pop() {
        for operation in operations {
            if let Operation::ApplyAction {
                kind: ActionKind::FlipCalledCoins,
                inputs,
                ..
            } = operation
            {
                calls.extend(inputs.iter().skip(2).map(|call| call.index));
            }
            if let Operation::Choose { out, .. } = operation {
                asked.push(out.index);
            }
            pending.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    !asked.is_empty()
        && asked.iter().all(|register| calls.contains(register))
        && vizier_rules::choice_prefix::staged_sequence(program)
}

/// Whether the payments of a delayed body are all required mana payments, and
/// it has one (rule 118.3c). Such a body asks for no decision: the payer makes
/// mana and pays, and the engine refuses a decline while the pool covers the
/// cost.
fn pays_as_required(body: &[Operation]) -> bool {
    let mut found = false;
    let mut pending = vec![body];
    while let Some(operations) = pending.pop() {
        for operation in operations {
            if let Operation::PayCost { cost, .. } = operation {
                if !cost.mandatory {
                    return false;
                }
                found = true;
            }
            pending.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    found
}

#[cfg(test)]
#[path = "delayed_departure_tests.rs"]
mod departure_tests;

#[cfg(test)]
#[path = "delayed_predecessor_tests.rs"]
mod predecessor_tests;

#[path = "delayed_players.rs"]
mod players;
#[path = "delayed_turn_player.rs"]
pub(super) mod turn_player;

/// The delayed registration and continuous contributions name the same
/// resolving ability, including its announced variables.
pub(super) fn register(scope: &mut Scope, boundary: ScheduleBoundaryKind) {
    register_step(scope, boundary, false);
}

fn register_step(scope: &mut Scope, boundary: ScheduleBoundaryKind, second: bool) {
    let linked = scope.ability();
    let timing = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: timing,
        value: boundary,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ScheduleProgram));
    let mut inputs = vec![linked, timing];
    if second {
        inputs.push(scope.emitter.constant(1));
    }
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleProgram,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    });
}

/// The payload inputs a scheduled program can receive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inputs {
    /// The controller and token definitions, which need no capture.
    Unnamed,
    /// The source besides those.
    Source,
    /// Exactly the source target and then the controller.
    SourceThenController,
}

impl Inputs {
    /// The source and one captured object, each an object parameter.
    fn beside_source(
        program: &Program,
        controller: Option<Register>,
        tokens: usize,
    ) -> Option<Self> {
        let mut objects = 0_usize;
        let mut definitions = 0_usize;
        for parameter in &program.parameters {
            if parameter.value_type == ValueType::Object {
                objects += 1;
            } else if parameter.value_type == ValueType::Definition {
                definitions += 1;
            } else if Some(*parameter) != controller {
                return None;
            }
        }
        (writes_its_captures(program) && definitions == tokens && objects == 2)
            .then_some(Self::Source)
    }

    /// `None` when a parameter has no binding at the boundary. A player
    /// parameter is bound to the controller, so no other player fits.
    fn of(program: &Program, controller: Option<Register>, tokens: usize) -> Option<Self> {
        // The move itself records what it performed, so no one has to give
        // that value.
        let mut own = program.clone();
        own.captures
            .retain(|capture| capture.tag != vizier_rules::PERFORMED_ENTRIES_CAPTURE);
        if !writes_its_captures(&own) {
            return None;
        }
        let mut objects = 0_usize;
        let mut definitions = 0_usize;
        for parameter in &program.parameters {
            if matches!(parameter.value_type, ValueType::Target | ValueType::Object) {
                objects += 1;
            } else if parameter.value_type == ValueType::Definition {
                definitions += 1;
            } else if Some(*parameter) != controller
                // The ability that owns the continuous effect of the body.
                && parameter.value_type != ValueType::Ability
            {
                return None;
            }
        }
        if definitions != tokens || objects > 1 {
            return None;
        }
        let pair = matches!(
            program.parameters.as_slice(),
            [source, player]
                if source.value_type == ValueType::Target && Some(*player) == controller
        );
        Some(if pair {
            Self::SourceThenController
        } else if objects == 1 {
            Self::Source
        } else {
            Self::Unnamed
        })
    }
}
