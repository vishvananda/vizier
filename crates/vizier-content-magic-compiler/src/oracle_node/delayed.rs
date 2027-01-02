//! A delayed trigger owns a separate program, with its own bindings (603.7).
#[path = "delayed_arrivals.rs"]
mod arrivals;
#[path = "delayed_created.rs"]
mod created_tokens;
#[path = "created_trigger.rs"]
pub(super) mod created_trigger;
#[path = "delayed_general.rs"]
pub(super) mod general;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    ActionKind, Capability, Operation, ProgramKind, ScheduleBoundaryKind, ScheduleStep, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

/// Complete a top-library exile once the independent delayed event and move
/// supply every operand of the deployed scheduled action.
fn face_down_top_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("face-down exile return with these operands"),
        )
    };
    let ir::Operation::CreateDelayedTrigger {
        event,
        start,
        expires,
        intervening_if,
        ..
    } = operation
    else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || scope.scheduled.is_some()
        || !matches!(start, ir::DelayedStart::Immediately)
        || expires.is_some()
        || intervening_if.is_some()
        || !matches!(
            event.as_ref(),
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point: ir::TurnPoint::EndStepBegins,
            }
        )
    {
        return Err(invalid(lowering));
    }
    let result = scope
        .face_down_top_exile
        .take()
        .ok_or_else(|| invalid(lowering))?;
    let mut later = Scope {
        resolution: Resolution::Triggered,
        face_down_return: Some(result),
        ..Scope::default()
    };
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    if !later.face_down_return_consumed || !later.emitter.body_is_empty() {
        return Err(invalid(lowering));
    }
    scope.ability();
    scope.controller();
    if !scope
        .emitter
        .emit_sole_program(crate::compiler_schedule::plan::top_card_face_down_schedule_program())
    {
        return Err(invalid(lowering));
    }
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::End,
        vizier_content_magic::scheduled_exile_return::program(),
    )));
    Ok(())
}

/// A regeneration shield defers its rider until the shield actually
/// replaces destruction. Its source is the regenerated object (701.19).
pub(super) fn reflexive(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("regeneration trigger with these operands"),
        )
    };
    let ir::Operation::WithReflexive {
        action,
        when: ir::ReflexiveWhen::Regenerates,
        body,
    } = operation
    else {
        return Err(invalid(lowering));
    };
    // A spell can create one shield on its announced target, then bind the
    // exact object of the regeneration event to an indefinite control rule.
    if scope.resolution == Resolution::Spell
        && scope.extent == Extent::Whole
        && scope.final_step
        && scope.scheduled.is_none()
        && scope.bindings.single_permanent_target()
        && scope.bindings.ordinary_creature_target
        && let ir::Operation::CreateRegenerationShields {
            objects: ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }),
        } = action.as_ref()
        && let ir::Operand::Program(body) = body.as_ref()
        && let [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::CreateContinuousEffect {
                        source: ir::ObjectRef::Source,
                        affected:
                            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                                slot: affected,
                                index: 0,
                            })),
                        changes,
                        duration: ir::Duration::Indefinite,
                        evaluation: ir::EffectEvaluation::Snapshot,
                    },
                ..
            },
        ] = body.instructions.as_slice()
        && slot.0 == affected.0
        && matches!(
            changes.as_slice(),
            [ir::Change::SetController(ir::PlayerRef::AbilityController)]
        )
    {
        lowering.field("action", |lowering| {
            super::operation::lower_operation(lowering, scope, action)
        })?;
        let spec = super::trigger::spec(
            crate::TriggerEventKind::Reflexive,
            crate::TriggerSubject::Source,
        );
        let mut child = super::group::triggered(
            spec,
            vec![crate::AbilityZone::Battlefield],
            vizier_content_magic::regeneration_control_program::resolution(),
        );
        let super::NodeAbility::Triggered(node) = &mut child else {
            return Err(invalid(lowering));
        };
        node.body
            .continuous
            .push(vizier_content_magic::regeneration_control_program::contribution());
        scope.scheduled = Some(Box::new(super::group::part(
            child,
            super::group::PartRole::Scheduled,
        )));
        return Ok(());
    }
    if scope.resolution != Resolution::Activated
        || scope.extent != Extent::Whole
        || scope.bindings.announces()
        || scope.scheduled.is_some()
        || !matches!(
            action.as_ref(),
            ir::Operation::CreateRegenerationShields {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source)
            }
        )
    {
        return Err(invalid(lowering));
    }
    let ir::Operand::Program(body) = body.as_ref() else {
        return Err(invalid(lowering));
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let [
        ir::CounterPlacement {
            kind,
            amount: ir::Expr::Constant(1),
            selection: None,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        },
    ] = placements.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let counter = super::vocabulary::counter_kind(lowering, kind)?;
    if !matches!(
        counter,
        crate::CounterKind::PlusOnePlusOne | crate::CounterKind::MinusOneMinusOne
    ) {
        return Err(invalid(lowering));
    }
    lowering.field("action", |lowering| {
        super::operation::lower_operation(lowering, scope, action)
    })?;
    // The observer has already identified the regenerated creature.
    // This parameter is its event target, not a fresh live-source query.
    let mut later = Scope::default();
    let object = later.emitter.parameter(ValueType::Target);
    later.emitter.begin_body();
    let amount = later.emitter.constant(1);
    let kind = later.emitter.constant(counter.runtime_tag());
    super::operation::propose(
        &mut later,
        vizier_rules::ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[object, kind, amount],
    );
    let spec = super::trigger::spec(
        crate::TriggerEventKind::Reflexive,
        crate::TriggerSubject::Source,
    );
    let child = super::group::triggered(
        spec,
        vec![crate::AbilityZone::Battlefield],
        later.emitter.finish(ProgramKind::TriggerResolution),
    );
    scope.scheduled = Some(Box::new(super::group::part(
        child,
        super::group::PartRole::Scheduled,
    )));
    Ok(())
}

/// Whether the only object that a body names is its source. Such a body does
/// not wait for the other creature of a combat pair.
fn names_source_alone(body: &ir::Program) -> bool {
    #[derive(Default)]
    struct Reads {
        source: bool,
        other: bool,
    }
    impl Visitor for Reads {
        fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
            if matches!(object, ir::ObjectRef::Source) {
                self.source = true;
            } else {
                self.other = true;
            }
            true
        }
    }
    let mut reads = Reads::default();
    body.walk(&mut reads);
    reads.source && !reads.other
}

/// A delayed effect retains the opposing creature's incarnation from the
/// declaration of blockers, even if combat changes before resolution.
fn schedule_pair(
    lowering: &mut Lowering,
    scope: &mut Scope,
    subject: crate::TriggerSubject,
    body: &ir::Program,
) -> Lowered<()> {
    if scope.extent == Extent::Whole
        && scope.scheduled.is_none()
        && subject == crate::TriggerSubject::AttachedObject
        && let Some((ir::ObjectRef::BlockPair(role), true, then)) =
            super::guarded::destroyed_then(body)
        && super::event_pair::opposite(subject, role)
        && let Some(reward) = counter_at_end(then)
    {
        use vizier_content_magic::combat_destruction_followup;
        let mut destruction = super::group::scheduled_part(
            crate::TriggerStep::EndOfCombat,
            combat_destruction_followup::destroy_and_arm(),
        );
        let super::frame::NodeAbility::Triggered(trigger) = &mut destruction.ability else {
            unreachable!()
        };
        trigger.body.scheduled = Some(Box::new(reward));
        scope.scheduled = Some(Box::new(destruction));
        scope.emitter.parameter(ValueType::Object);
        scope.emitter.parameter(ValueType::Object);
        scope.ability();
        return scope
            .emitter
            .emit_sole_program(combat_destruction_followup::observe_combat())
            .then_some(())
            .ok_or_else(|| {
                lowering.refuse(
                    "Program",
                    body,
                    NodeCapability::Engine("delayed combat trigger with a follow-up"),
                )
            });
    }
    // The delayed program binds the other creature as its only parameter, and
    // its body lowers as any other body does.
    if scope.extent != Extent::Whole || scope.scheduled.is_some() {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("end of combat trigger of a pair with this body"),
        ));
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let target = later.emitter.parameter(ValueType::Target);
    later.scheduled_pair = Some((subject, target));
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    let tokens = std::mem::take(&mut later.tokens);
    let continuous = std::mem::take(&mut later.continuous);
    let mut part = super::group::scheduled_part(
        crate::TriggerStep::EndOfCombat,
        later.emitter.finish(ProgramKind::TriggerResolution),
    );
    // The body creates its tokens and continuous effects from its own
    // definitions.
    if let super::frame::NodeAbility::Triggered(child) = &mut part.ability {
        child.body.tokens = tokens;
        child.body.continuous = continuous;
    }
    scope.scheduled = Some(Box::new(part));
    scope.emitter.parameter(ValueType::Object);
    scope.ability();
    if !scope
        .emitter
        .emit_sole_program(crate::compiler_schedule::delayed_destroy_program())
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("end of combat trigger of a combat pair"),
        ));
    }
    Ok(())
}

/// A successful destruction arms one counter on the original combatant.
/// The reward retains that object even if the attachment has moved.
fn counter_at_end(then: &ir::Program) -> Option<super::group::NodePart> {
    let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return None;
    };
    let body = next_end_step(operation)?;
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterPlacement {
            kind: oracle_ir::counter::CounterKind::PowerToughness(1, 1),
            amount: ir::Expr::Constant(1),
            selection: None,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    let mut reward = super::group::scheduled_part(
        crate::TriggerStep::End,
        crate::compiler_schedule::counter_followup_program(),
    );
    reward.role = super::group::PartRole::ScheduledFollowup;
    Some(reward)
}

/// Register an independently cancellable delayed life change for the player
/// observed by the enclosing trigger. The scheduler uses that same player as
/// payer, draw-step owner, and delayed life-loss recipient.
pub(super) fn unless_paid(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    use ir::{Expr, Instruction, Operand, PlayerRef, PlayerSet};
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("payable delayed trigger with these operands"),
        )
    };
    let ir::Operation::DelayedUnlessPaid {
        event,
        body,
        payer,
        mana,
    } = operation
    else {
        return Err(invalid(lowering));
    };
    let Operand::Term {
        family,
        form,
        operands,
    } = event.as_ref()
    else {
        return Err(invalid(lowering));
    };
    if family != "FutureTrigger"
        || form != "AtTheBeginningOfPlayersNextDrawStep"
        || !matches!(
            operands.as_slice(),
            [Operand::Player(PlayerRef::EventSubject)]
        )
        || !matches!(payer, PlayerRef::EventSubject)
        || scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || scope.scheduled.is_some()
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
        || !matches!(scope.event_player, super::bindings::EventPlayer::Available)
    {
        return Err(invalid(lowering));
    }
    let Operand::Program(payload) = body.as_ref() else {
        return Err(invalid(lowering));
    };
    let [
        Instruction::Effect {
            operation:
                ir::Operation::LoseLife {
                    players: PlayerSet::One(PlayerRef::EventSubject),
                    amount: Expr::Constant(amount),
                },
            ..
        },
    ] = payload.instructions.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let Operand::List(symbols) = mana.as_ref() else {
        return Err(invalid(lowering));
    };
    let [
        Operand::Term {
            family,
            form,
            operands,
        },
    ] = symbols.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let [Operand::Integer(cost)] = operands.as_slice() else {
        return Err(invalid(lowering));
    };
    if family != "ManaSymbol"
        || form != "ManaCostGeneric"
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount)
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(cost)
    {
        return Err(invalid(lowering));
    }

    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let player = later.controller();
    later.event_player = super::bindings::EventPlayer::Read(player);
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, payload)
    })?;
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::Draw,
        later.emitter.finish(ProgramKind::TriggerResolution),
    )));
    let ability = scope.ability();
    let player = super::players::lower_player(lowering, scope, payer)?;
    scope.cancellable_payer = Some(player);
    let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: boundary,
        value: ScheduleBoundaryKind::controller(ScheduleStep::Draw),
    });
    let cost = scope.emitter.constant(*cost);
    scope.emitter.require(Capability::CoreAction(
        ActionKind::ScheduleCancellableProgram,
    ));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleCancellableProgram,
        inputs: vec![ability, boundary, player, cost],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(())
}

/// Capture the source incarnation when an ability registers an owner-hand
/// return. The delayed move must not follow a later incarnation of that card.
fn source_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    destination: destination @ ir::MovementDestination::OwnersHand(_),
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if next_end_step(operation).is_none() || !qualifiers.is_empty() {
        return None;
    }
    Some((|| {
        let straight_line = match scope.extent {
            Extent::Whole => scope.emitter.body_is_empty(),
            Extent::Step => scope.final_step,
            Extent::Branch => false,
        };
        if scope.resolution != Resolution::Activated
            || !straight_line
            || scope.scheduled.is_some()
            || !scope
                .emitter
                .capture_available(crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE)
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("return of the source card at a step with these operands"),
            ));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let target = later.emitter.parameter(ValueType::Target);
        later.emitter.begin_body();
        super::movement::lower_move(lowering, &mut later, target, destination, false)?;
        let program = later.emitter.finish(ProgramKind::TriggerResolution);
        let source = scope.source_object().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                &ir::ObjectRef::Source,
                NodeCapability::Engine("delayed trigger of this source"),
            )
        })?;
        scope.emitter.capture(vizier_rules::CaptureSpec {
            tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
            value: source,
        });
        let linked = scope.ability();
        let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
        scope.emitter.push(Operation::ConstScheduleBoundary {
            out: boundary,
            value: ScheduleBoundaryKind::any(ScheduleStep::End),
        });
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::ScheduleProgram));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: vec![linked, boundary],
            continuation_slot: None,
            item_bound: 1,
        });
        scope.scheduled = Some(Box::new(super::group::scheduled_part(
            crate::TriggerStep::End,
            program,
        )));
        Ok(())
    })())
}

/// Whether the body names one object that an earlier instruction of the
/// creator chose, moved or made.
fn reads_earlier_object(scope: &Scope, body: &ir::Program) -> bool {
    struct Read<'a>(&'a Scope, bool);
    impl Visitor for Read<'_> {
        fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
            if let ir::ObjectRef::Result { result, .. } = object {
                self.1 |= super::result_objects::produced(self.0, result.0);
            }
            !self.1
        }
    }
    let mut read = Read(scope, false);
    body.walk(&mut read);
    read.1
}

/// A boundary payload may read the original announced permanent. The
/// scheduler binds one captured target to the linked resolution. These are
/// the programs that the catalog holds for the last instruction of an
/// ability; `general` takes every other body and place.
fn captured_target_boundary(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    // The object that an earlier instruction made is no target.
    // `general` captures it.
    if !scope.bindings.single_permanent_target() || reads_earlier_object(scope, body) {
        return None;
    }
    let (point, _) = turn_step_payload(operation)?;
    let (step, boundary_step) = if matches!(point, ir::TurnPoint::EndStepBegins) {
        (crate::TriggerStep::End, ScheduleStep::End)
    } else if matches!(point, ir::TurnPoint::CombatEnds) {
        (crate::TriggerStep::EndOfCombat, ScheduleStep::EndOfCombat)
    } else {
        return None;
    };
    let tag = if scope.chosen_snow_landwalk {
        crate::compiler_schedule::DELAYED_TARGET_CAPTURE
    } else {
        crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
    };
    if scope.resolution == Resolution::Other
        || scope.extent == Extent::Branch
        || scope.scheduled.is_some()
        || !scope.final_step
    {
        return None;
    }
    let target = scope.bindings.target(0, 0)?.register;
    let shared_target =
        scope.chosen_snow_landwalk || scope.emitter.only_locked_target_capture(tag, target);
    let power_captures = scope.emitter.target_power_captures(tag, target);
    if !scope.emitter.capture_available(tag) && !shared_target && !power_captures {
        return None;
    }
    let mut lowered = || -> Lowered<bool> {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("delayed trigger of a target with this body"),
            )
        };
        let mut later = Scope {
            resolution: Resolution::Triggered,
            bindings: super::bindings::Bindings::with_source(),
            ..Scope::default()
        };
        let captured = later.emitter.parameter(ValueType::Target);
        later.bindings.bind_target(0, 0, captured, true);
        later.emitter.begin_body();
        let mut conditional = false;
        let program = if target_controller_sacrifice(body) {
            later
                .emitter
                .require(Capability::CoreAction(ActionKind::SacrificeObject));
            later.emitter.push(Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![captured],
                continuation_slot: None,
                item_bound: 1,
            });
            later.emitter.finish(ProgramKind::TriggerResolution)
        } else if ability_controller_sacrifice(body) {
            // The delayed ability's controller is fixed when it is created.
            // The runtime filters the captured incarnation by its current
            // controller before proposing the sacrifice.
            crate::compiler_schedule::linked_controlled_sacrifice_program()
        } else if let Some(result) = captured_attack_condition(lowering, body) {
            conditional = true;
            result?
        } else {
            lowering.field("body", |lowering| {
                super::body::lower_program(lowering, &mut later, body)
            })?;
            let program = later.emitter.finish(ProgramKind::TriggerResolution);
            let mut return_scope = Scope {
                resolution: Resolution::Triggered,
                ..Scope::default()
            };
            let return_target = return_scope.emitter.parameter(ValueType::Target);
            return_scope.emitter.begin_body();
            let owner_hand = ir::MovementDestination::OwnersHand(ir::CardArrival::default());
            let return_program = super::movement::lower_move(
                lowering,
                &mut return_scope,
                return_target,
                &owner_hand,
                false,
            )
            .ok()
            .map(|()| return_scope.emitter.finish(ProgramKind::TriggerResolution));
            // The linked move skips a permanent that has left the
            // battlefield (rules 400.7 and 603.7c).
            if return_program.as_ref() == Some(&program) {
                crate::compiler_schedule::linked_captured_object_move_program(
                    crate::ZoneMoveDestination::OwnerHand,
                    false,
                )
            } else if program == crate::compiler_schedule::linked_destroy_program(None, true)
                || program == crate::compiler_activated_random_sacrifice::lower_delayed_random_target_sacrifice()
                || program == crate::compiler_schedule::linked_destroy_program(None, false)
            {
                program
            } else if scope.resolution == Resolution::Activated && destroy_captured_pair(&program) {
                // This deployed continuation binds the captured target and
                // the original source independently and destroys them in one
                // batch, including when both references name the same object.
                crate::compiler_schedule::linked_destroy_source_and_target_program()
            } else {
                return Ok(false);
            }
        };
        let linked = scope.ability();
        // The power schedule has one program form. A pump by another number
        // has the same captures, so a plain body beside it goes to the
        // general lowering, which must find the program as it was.
        let before = (power_captures && !conditional).then(|| scope.emitter.clone());
        scope.emitter.capture(vizier_rules::CaptureSpec {
            tag,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        });
        if !shared_target && !power_captures {
            scope.emitter.push(Operation::Capture {
                capture_tag: tag,
                value: target,
            });
        }
        let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
        scope.emitter.push(Operation::ConstScheduleBoundary {
            out: boundary,
            value: ScheduleBoundaryKind::any(boundary_step),
        });
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::ScheduleProgram));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: vec![linked, boundary],
            continuation_slot: None,
            item_bound: 1,
        });
        if scope.chosen_snow_landwalk
            && vizier_content_magic::scheduled_land_type_choice_boundary(
                &scope.emitter.clone().finish(ProgramKind::Resolution),
            ) != Some(ScheduleBoundaryKind::any(boundary_step))
        {
            return Err(invalid(lowering));
        }
        scope.chosen_snow_landwalk = false;
        if power_captures
            && vizier_content_magic::scheduled_target_power_boundary(
                &scope.emitter.clone().finish(ProgramKind::Resolution),
            ) != Some(ScheduleBoundaryKind::any(boundary_step))
        {
            let Some(before) = before else {
                return Err(invalid(lowering));
            };
            scope.emitter = before;
            return Ok(false);
        }
        scope.scheduled = Some(Box::new(super::group::scheduled_part(step, program)));
        Ok(true)
    };
    match lowered() {
        Ok(true) => Some(Ok(())),
        Ok(false) => None,
        Err(refused) => Some(Err(refused)),
    }
}

/// Verify the independently lowered pair selection and destruction before
/// using the scheduler's equivalent, bounded two-object continuation. The
/// continuation's destroy action itself rejects departed incarnations.
fn destroy_captured_pair(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{QueryKind, RegionKind, SelectorKind};
    let [target, source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: query,
        },
        Operation::Select {
            out: pair,
            selector: SelectorKind::ObjectsFromPair,
            inputs: pair_inputs,
            maximum: 2,
        },
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: present,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs: filter,
            maximum: 2,
        },
        Operation::ConstBool {
            out: allowed,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs: destroy,
            continuation_slot: None,
            item_bound: 2,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && source.value_type == ValueType::Object
        && query.as_slice() == [*target]
        && pair_inputs.as_slice() == [*source, *object]
        && filter.as_slice() == [*pair, *region]
        && destroy.as_slice() == [*present, *allowed]
}

/// A sacrifice by the ability controller must retain that player, rather
/// than silently transferring the instruction to the permanent's controller.
fn ability_controller_sacrifice(body: &ir::Program) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Sacrifice {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: ir::ObjectSet::One(ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                }),
                choose: None,
            },
            ..
        }]
    )
}

/// Lower the current-turn attack predicate over the captured incarnation.
/// The scheduler currently admits only its existing conditional destruction
/// program, so independently lower and verify the consequent before linking.
fn captured_attack_condition(
    lowering: &mut Lowering,
    body: &ir::Program,
) -> Option<Lowered<vizier_rules::Program>> {
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (condition, attacked) = if let ir::Condition::Not(inner) = condition {
        (inner.as_ref(), false)
    } else {
        (condition, true)
    };
    let ir::Condition::ObjectMatches {
        object,
        filter: ir::ObjectFilter::Condition(test),
    } = condition
    else {
        return None;
    };
    if !matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) || !matches!(
        super::turn_history::history_at_least_one(test),
        Some(ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        })
    ) {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("delayed trigger with an attack history condition"),
            )
        };
        if !otherwise.instructions.is_empty() {
            return Err(invalid(lowering));
        }
        let mut branch = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let target = branch.emitter.parameter(ValueType::Target);
        branch.bindings.bind_target(0, 0, target, true);
        branch.emitter.begin_body();
        lowering.field("then", |lowering| {
            super::body::lower_program(lowering, &mut branch, then)
        })?;
        if branch.emitter.finish(ProgramKind::TriggerResolution)
            != crate::compiler_schedule::linked_destroy_program(None, true)
        {
            return Err(invalid(lowering));
        }
        let condition = if attacked {
            crate::EffectCondition::ObjectAttackedThisTurn
        } else {
            crate::EffectCondition::ObjectDidNotAttackThisTurn
        };
        Ok(crate::compiler_schedule::linked_destroy_program(
            Some(&condition),
            true,
        ))
    })())
}

/// The affected permanent's current controller performs this sacrifice.
/// The captured target is an incarnation, not a fresh announcement (603.7).
fn target_controller_sacrifice(body: &ir::Program) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controller_object)),
                    objects: ir::ObjectSet::One(object),
                    choose: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) && matches!(
        controller_object.as_ref(),
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

/// The controller of the resolving ability draws at the next turn's
/// upkeep. Other players, time windows and intervening conditions need
/// their own scheduling and capture contracts.
pub(crate) fn next_upkeep_draw(operation: &ir::Operation) -> bool {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::NextTurn,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::UpkeepBegins,
        }
    ) && matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            },
            ..
        }]
    )
}

/// Consume the exact shield receipt in a next-end-step counter placement.
/// The runtime's linked payload receives the target and prevention total.
fn prevention_counter(
    _lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let (receipt, slot, index) = scope.prevention_receipt.take()?;
    if next_end_step(operation).is_none() || scope.scheduled.is_some() || !scope.final_step {
        return None;
    }
    // The payload owners publish typed counter and value facts in a
    // separate scope; the scheduler validates their shared receipt.
    if body.instructions.len() != 1 {
        return None;
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        prevention_payload: true,
        ..Scope::default()
    };
    later.emitter.begin_body();
    let mut probe = Lowering::default();
    if super::body::lower_program(&mut probe, &mut later, body).is_err() {
        return None;
    }
    let (observed, target_slot, target_index, counter) = later.prevention_counter?;
    if observed != receipt
        || target_slot != slot
        || target_index != index
        || !later.emitter.body_is_empty()
    {
        return None;
    }
    let (target, amount) = scope.emitter.prevention_shield_operands()?;
    let ability = scope.ability();
    scope
        .emitter
        .promote_prevention_shield(target, amount, counter.runtime_tag(), ability);
    let payload = crate::compiler_schedule::prevention_counter_program(counter, 1);
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::End,
        payload,
    )));
    Some(Ok(()))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Lowered<()> {
    if let Some(result) = super::delayed_presence::lower(lowering, scope, operation, body) {
        return result;
    }
    if let Some(result) = created_tokens::register(lowering, scope, operation, body) {
        return result;
    }
    if matches!(operation, ir::Operation::CreateDelayedTrigger {
        event, start: ir::DelayedStart::Immediately,
        expires: Some(ir::Duration::EndOfTurn), intervening_if: None, ..
    } if matches!(event.as_ref(), ir::EventSpec::Turn {
        players: ir::PlayerSet::All, point: ir::TurnPoint::CombatEnds
    })) {
        return combat_history_schedule(lowering, scope, operation, body);
    }
    if let Some(result) = arrivals::register(lowering, scope, operation, body) {
        return result;
    }
    if let Some(receipt) = scope.damage_death_move.take() {
        return control_loss_return(lowering, scope, operation, body, receipt);
    }
    if scope.event_successor_zone == Some(crate::AbilityZone::Graveyard)
        && next_end_step(operation).is_some()
        && let Some(result) = scheduled_successor_return(lowering, scope, operation, body)
    {
        return result;
    }
    if let Some((receipt, 2)) = scope.target_mana_payment {
        return target_attack(lowering, scope, operation, body, receipt);
    }
    if let Some(host_result) = scope.aura_host_return.take() {
        return schedule_aura_return(lowering, scope, operation, body, host_result);
    }
    if scope.registered_attack_player.is_some() {
        return registered_attack(lowering, scope, operation, body);
    }
    if let Some((receipt, keyword)) = scope.copy_creation.take() {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("delayed exile of a created copy with these operands"),
            )
        };
        if !scope.final_step
            || scope.scheduled.is_some()
            || !matches!(operation, ir::Operation::CreateDelayedTrigger {
                event, start: ir::DelayedStart::Immediately, expires: None,
                intervening_if: None, ..
            } if matches!(event.as_ref(), ir::EventSpec::Turn {
                players: ir::PlayerSet::All, point: ir::TurnPoint::CombatEnds
            }))
        {
            return Err(invalid(lowering));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            copy_exile_receipt: Some(receipt),
            ..Scope::default()
        };
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            super::body::lower_program(lowering, &mut later, body)
        })?;
        if body.instructions.len() != 1
            || !later.copy_exile_seen
            || !later.emitter.program_is_empty()
        {
            return Err(invalid(lowering));
        }
        let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
        let definition = scope.emitter.parameter(ValueType::Definition);
        let controller = scope.controller();
        let ability = scope.ability();
        let program = vizier_content_magic::token_copy_program::program(
            keyword.runtime_tag(),
            true,
            ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat),
            ProgramKind::TriggerResolution,
        );
        if program.parameters.as_slice() != [source, definition, controller, ability]
            || !scope.emitter.emit_sole_program(program)
        {
            return Err(invalid(lowering));
        }
        let movement = crate::compiler_schedule::linked_captured_object_move_program(
            crate::ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Exile,
                placement: crate::ZoneMovePlacement::Top,
            },
            true,
        );
        scope.scheduled = Some(Box::new(super::group::scheduled_part(
            crate::TriggerStep::EndOfCombat,
            movement,
        )));
        scope.copy_schedule_complete = true;
        return Ok(());
    }
    if scope.face_down_top_exile.is_some() {
        return face_down_top_return(lowering, scope, operation, body);
    }
    if let Some(result) = prevention_counter(lowering, scope, operation, body) {
        return result;
    }
    if let Some(result) = source_release(lowering, scope, operation, body) {
        return result;
    }
    if let Some(subject) = scope.pair
        && let ir::Operation::CreateDelayedTrigger {
            event,
            start: ir::DelayedStart::Immediately,
            expires: None,
            intervening_if: None,
            ..
        } = operation
        && matches!(
            event.as_ref(),
            ir::EventSpec::Turn {
                players: ir::PlayerSet::All,
                point: ir::TurnPoint::CombatEnds
            }
        )
        && !names_source_alone(body)
    {
        return schedule_pair(lowering, scope, subject, body);
    }
    if let Some(result) = source_return(lowering, scope, operation, body) {
        return result;
    }
    if let Some(result) = source_boundary(lowering, scope, operation, body) {
        return result;
    }
    let token_body = matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::CreateTokens {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                ..
            },
            ..
        }]
    );
    if !token_body && let Some(result) = captured_target_boundary(lowering, scope, operation, body)
    {
        return result;
    }
    general::lower(lowering, scope, operation, body, token_body)
}

/// Capture the announced creature and lower the delayed body in its own scope.
fn combat_history_schedule(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger over the combat history of one creature"),
        )
    };
    if scope.resolution != Resolution::Spell
        || !scope.final_step
        || scope.extent != Extent::Whole
        || scope.scheduled.is_some()
        || scope.bindings.first_target_type != Some(crate::PermanentType::Creature)
        || !scope.bindings.single_permanent_target()
    {
        return Err(invalid(lowering));
    }
    let target = scope
        .bindings
        .target(0, 0)
        .ok_or_else(|| invalid(lowering))?
        .register;
    let mut later = Scope {
        resolution: Resolution::Triggered,
        combat_history_target: true,
        ..Scope::default()
    };
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    if later.combat_history_target {
        return Err(invalid(lowering));
    }
    let program = later.emitter.finish(ProgramKind::TriggerResolution);
    let tag = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
    if !scope.emitter.capture_available(tag) {
        return Err(invalid(lowering));
    }
    scope.emitter.capture(vizier_rules::CaptureSpec {
        tag,
        kind: vizier_rules::CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: target,
    });
    let ability = scope.ability();
    let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: boundary,
        value: ScheduleBoundaryKind::any(ScheduleStep::ThisTurnEndOfCombat),
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ScheduleProgram));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleProgram,
        inputs: vec![ability, boundary],
        continuation_slot: None,
        item_bound: 1,
    });
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::EndOfCombat,
        program,
    )));
    Ok(())
}

/// Retain the source incarnation, not the card's later incarnation, for a
/// boundary action. A controller-of-source sacrifice uses its controller at
/// the boundary; an ability-controller sacrifice keeps the original player.
fn source_boundary(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation: action, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let program = if let ir::Operation::Destroy {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        regeneration,
    } = action
    {
        crate::compiler_schedule::linked_destroy_program(None, *regeneration)
    } else if let ir::Operation::Sacrifice {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
        choose: None,
    } = action
        && matches!(object.as_ref(), ir::ObjectRef::Source)
    {
        let mut later = Scope::default();
        let target = later.emitter.parameter(ValueType::Target);
        later
            .emitter
            .require(Capability::CoreAction(ActionKind::SacrificeObject));
        later.emitter.push(Operation::ApplyAction {
            kind: ActionKind::SacrificeObject,
            inputs: vec![target],
            continuation_slot: None,
            item_bound: 1,
        });
        later.emitter.finish(ProgramKind::TriggerResolution)
    } else if let ir::Operation::Sacrifice {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        choose: None,
    } = action
    {
        crate::compiler_schedule::linked_controlled_sacrifice_program()
    } else {
        return None;
    };
    // `general` takes each other boundary, creator and place.
    if next_end_step(operation).is_none()
        || scope.resolution != Resolution::Activated
        || scope.extent == Extent::Branch
        || !scope.final_step
        || scope.scheduled.is_some()
    {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("second delayed capture"),
            )
        };
        let mut tag = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
        let shared = scope.continuous_source.is_some_and(|source| {
            scope.emitter.public_departure_prefix()
                && scope.emitter.only_locked_target_capture(tag, source)
        });
        if !shared {
            // Another effect holds the first tag. The engine then gives the
            // schedule only the object that is captured for it.
            if !scope.emitter.capture_available(tag) {
                tag = vizier_rules::SCHEDULED_REFERENCE_CAPTURE;
            }
            if !scope.emitter.capture_available(tag) {
                return Err(invalid(lowering));
            }
            let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
            scope.emitter.capture(vizier_rules::CaptureSpec {
                tag,
                kind: vizier_rules::CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: tag,
                value: source,
            });
        }
        let ability = scope.ability();
        let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
        scope.emitter.push(Operation::ConstScheduleBoundary {
            out: boundary,
            value: ScheduleBoundaryKind::any(ScheduleStep::End),
        });
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::ScheduleProgram));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: vec![ability, boundary],
            continuation_slot: None,
            item_bound: 1,
        });
        scope.scheduled = Some(Box::new(super::group::scheduled_part(
            crate::TriggerStep::End,
            program,
        )));
        Ok(())
    })())
}

#[test]
fn source_pump_and_current_controller_sacrifice_compile() {
    use super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "{1}{R}: This creature gets +2/+0 and gains flying. Its controller sacrifices it at the beginning of the next end step. Activate only once and only if you control a snow Mountain.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let parent = &card.abilities[0];
    let child = &card.abilities[1];
    let activation = parent.spec.activation.as_ref().unwrap();
    assert_eq!(
        activation.tracking,
        crate::ActivationTracking::OncePerObject
    );
    assert_eq!(
        activation.conditions[0].value,
        crate::ActivationConditionValue::ActivatorControlsSnowMountain
    );
    assert_eq!(
        parent.link.as_ref().unwrap().group,
        child.link.as_ref().unwrap().group
    );
    assert_eq!(parent.continuous_programs.len(), 2);
    assert!(parent.program.captures.iter().any(|capture| {
        capture.tag == crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
            && capture.kind == vizier_rules::CaptureKind::LockedTarget
    }));
    assert!(parent.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(
            vizier_content_magic::StaticOperation::ModifyConstantPowerToughness {
                power: 2,
                toughness: 0,
                ..
            }
        )
    )));
    assert!(parent.continuous_programs.iter().any(|program| matches!(
        vizier_content_magic::decode_static_operation(program),
        Ok(vizier_content_magic::StaticOperation::GrantKeyword {
            keyword: crate::GrantedKeyword::Flying,
            ..
        })
    )));
    assert!(parent.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstDuration {
            value: vizier_rules::DurationKind::Permanent,
            ..
        }
    )));
    assert!(parent.program.operations.iter().any(|op| matches!(op,
        Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::End))));
    assert!(parent.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(parent.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    assert!(child.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::SacrificeObject, inputs, .. }
        if inputs == &child.program.parameters)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_boundary_captures_incarnation_and_checks_timing_and_actor() {
    let delayed = serde_json::json!({"kind":"CreateDelayedTrigger","args":{
        "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
        "start":"Immediately","expires":null,"intervening_if":null,
        "body":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{
            "kind":"Sacrifice","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"players":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"Source"}}},"choose":null}
        }}}]}
    }});
    let lower = |value: serde_json::Value| {
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            bindings: super::bindings::Bindings::with_source(),
            final_step: true,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
            panic!("delayed")
        };
        let result = super::delayed::lower(&mut Lowering::default(), &mut scope, &operation, body);
        (result.is_ok(), scope)
    };
    let (accepted, scope) = lower(delayed.clone());
    assert!(accepted);
    assert!(scope.scheduled.is_some());
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.captures.iter().any(|capture| capture.tag
        == crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
        && capture.kind == vizier_rules::CaptureKind::SourceAtCreation));
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    let mut wrong = delayed.clone();
    wrong["args"]["expires"] = serde_json::json!("EndOfTurn");
    assert!(!lower(wrong).0);
    let mut wrong = delayed.clone();
    wrong["args"]["event"]["Turn"]["point"] = serde_json::json!("CombatEnds");
    assert!(!lower(wrong).0);
    let mut wrong = delayed;
    wrong["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["players"]["args"]["args"]
        ["kind"] = serde_json::json!("EventSubject");
    assert!(!lower(wrong).0);
}

#[test]
fn source_boundary_keeps_a_different_prior_capture_apart() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger","args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
            "start":"Immediately","expires":null,"intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{
                "kind":"Sacrifice","args":{"objects":{"kind":"One","args":{"kind":"Source"}},
                    "players":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"Source"}}},"choose":null}
            }}}]}
        }
    })).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: super::bindings::Bindings::with_source(),
        final_step: true,
        ..Scope::default()
    };
    let source = scope.emitter.target(ValueType::Target);
    let other = scope.emitter.target(ValueType::Target);
    scope.continuous_source = Some(source);
    scope.emitter.capture(vizier_rules::CaptureSpec {
        tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
        kind: vizier_rules::CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
        value: other,
    });
    if let ir::Operation::CreateDelayedTrigger { body, .. } = &operation {
        lower(&mut Lowering::default(), &mut scope, &operation, body).unwrap();
    } else {
        panic!("delayed trigger")
    }
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.captures.iter().any(|capture| capture.tag
        == vizier_rules::SCHEDULED_REFERENCE_CAPTURE
        && capture.kind == vizier_rules::CaptureKind::SourceAtCreation));
}

#[test]
fn source_destruction_schedule_compiles_with_normal_path() {
    use super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Artifact",
        "{1}: Destroy this artifact at the beginning of the next end step.",
    );
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    assert_eq!(
        card.abilities[1].program,
        crate::compiler_schedule::linked_destroy_program(None, true)
    );
    assert!(
        card.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                }
            ))
    );
    assert!(
        card.abilities[0]
            .program
            .captures
            .iter()
            .any(|capture| capture.kind == vizier_rules::CaptureKind::SourceAtCreation)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn mana_and_delayed_opponent_control_keep_linked_payload() {
    use super::{CompilePath, tests::probe_source};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Land",
        "{T}: Add one mana of any color. An opponent gains control of this land at the beginning of the next end step.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    let primary = &card.abilities[0];
    assert_eq!(
        primary.link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    assert!(
        primary
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation,
        Operation::ConstScheduleBoundary { value, .. }
            if *value == ScheduleBoundaryKind::any(ScheduleStep::End)))
    );
    assert_eq!(
        card.abilities[1].program,
        vizier_content_magic::opponent_control_program::program()
    );
    assert!(card.abilities[1].continuous_programs.is_empty());
    assert_eq!(primary.continuous_programs.len(), 1);
    assert_eq!(
        primary.program.captures,
        primary.continuous_programs[0].captures
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn delayed_control_checks_recipient_object_and_duration() {
    use serde_json::json;
    let base = json!({"kind":"GiveControl","args":{
        "objects":{"kind":"One","args":{"kind":"Source"}},
        "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
        "until":null}});
    let lower = |value| {
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            delayed_boundary_payload: true,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        let result =
            super::operation::lower_operation(&mut Lowering::default(), &mut scope, &operation);
        (result.is_ok(), scope)
    };
    let (accepted, scope) = lower(base.clone());
    assert!(accepted);
    assert_eq!(
        scope.emitter.finish(ProgramKind::TriggerResolution),
        vizier_content_magic::opponent_control_program::program()
    );
    assert_eq!(scope.continuous.len(), 1);
    // Every other form is a control effect of its own, not the whole program.
    let sole = |value| {
        let (accepted, scope) = lower(value);
        accepted
            && scope.emitter.finish(ProgramKind::TriggerResolution)
                == vizier_content_magic::opponent_control_program::program()
    };
    let mut other = base.clone();
    other["args"]["players"]["args"]["kind"] = json!("Active");
    assert!(!sole(other));
    let mut other = base.clone();
    other["args"]["objects"]["args"]["kind"] = json!("EventSubject");
    assert!(!sole(other));
    let mut other = base;
    other["args"]["until"] = json!("EndOfTurn");
    assert!(!sole(other));
}

/// Watch the original source for either departure or untapping, and retain
/// the target captured by the resolving ability for the linked program.
fn source_release(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start,
        expires,
        intervening_if,
        ..
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::AnyOf(events) = event.as_ref() else {
        return None;
    };
    let is_source_event = |event: &ir::EventSpec, wanted: ir::ObjectEvent| matches!(event, ir::EventSpec::Object { event, objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source) } if *event == wanted);
    if events.len() != 2
        || !events
            .iter()
            .any(|event| is_source_event(event, ir::ObjectEvent::LeavesBattlefield))
        || !events
            .iter()
            .any(|event| is_source_event(event, ir::ObjectEvent::BecomesUntapped))
    {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine(
                    "delayed trigger for an untap of the source with these operands",
                ),
            )
        };
        if !matches!(start, ir::DelayedStart::Immediately)
            || expires.is_some()
            || intervening_if.is_some()
            || scope.resolution != Resolution::Activated
            || scope.extent == Extent::Branch
            || !scope.final_step
            || scope.scheduled.is_some()
            || !scope.bindings.single_permanent_target()
            || !scope.emitter.public_departure_prefix()
        {
            return Err(invalid(lowering));
        }
        let target = scope
            .bindings
            .target(0, 0)
            .ok_or_else(|| invalid(lowering))?
            .register;
        let existing = scope.emitter.only_locked_target_capture(0, target)
            || scope.emitter.target_and_controller_captures(target);
        if !existing && !scope.emitter.has_no_captures() {
            return Err(invalid(lowering));
        }
        let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
        let mut later = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let captured = later.emitter.parameter(ValueType::Target);
        later.bindings.bind_target(0, 0, captured, true);
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            super::body::lower_program(lowering, &mut later, body)
        })?;
        let program = later.emitter.finish(ProgramKind::TriggerResolution);
        if program != crate::compiler_schedule::linked_destroy_program(None, true)
            && program != crate::compiler_schedule::linked_destroy_program(None, false)
        {
            return Err(invalid(lowering));
        }
        if !existing {
            scope.emitter.capture(vizier_rules::CaptureSpec {
                tag: 0,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: 0,
                value: target,
            });
        }
        let observed = super::objects::as_target(scope, source);
        let ability = scope.ability();
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: vizier_rules::DurationKind::Permanent,
        });
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, observed, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        let mut spec = super::trigger::spec(
            crate::TriggerEventKind::ZoneChange,
            crate::TriggerSubject::Any,
        );
        spec.from_zone = Some(crate::AbilityZone::Battlefield);
        spec.additional_events
            .push(crate::TriggerEventKind::BecomesUntapped);
        scope.scheduled = Some(Box::new(super::group::part(
            super::group::triggered(spec, vec![crate::AbilityZone::Battlefield], program),
            super::group::PartRole::Scheduled,
        )));
        Ok(())
    })())
}

#[test]
fn delayed_draw_has_a_linked_program_and_an_upkeep_boundary() {
    use super::tests::probe_source;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text) in [
        (
            "Instant",
            "You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        (
            "Creature",
            "When this creature enters, draw a card at the beginning of the next turn's upkeep.",
        ),
        (
            "Artifact",
            "{T}, Sacrifice this artifact: Look at a card at random in target player's hand. You draw a card at the beginning of the next turn's upkeep.",
        ),
    ] {
        let source = probe_source(kind, text);
        let (path, node) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = node.unwrap();
        let matched = compiler.compile(&source, &rules).unwrap();
        assert_eq!(card.abilities.len(), 2);
        assert_eq!(matched.abilities.len(), 2);
        for (actual, old) in card.abilities.iter().zip(&matched.abilities) {
            assert_eq!(actual.link, old.link);
            assert_eq!(actual.ordinal, old.ordinal);
            assert_eq!(actual.intrinsic, old.intrinsic);
            assert!(actual.spec.effects.is_empty());
        }
        let primary = &card.abilities[0];
        if kind == "Artifact" {
            let ops = &primary.program.operations;
            let random = ops
                .iter()
                .find_map(|op| {
                    if let Operation::ConstBool { out, value: true } = op {
                        Some(*out)
                    } else {
                        None
                    }
                })
                .expect("random hand card");
            assert!(ops.iter().any(|op| matches!(op, Operation::ApplyAction {
                kind: ActionKind::InspectHand, inputs, ..
            } if matches!(inputs.as_slice(), [viewer, owner, flag] if viewer != owner && *flag == random))));
        }
        assert!(primary.program.operations.iter().any(|op| matches!(op,
            Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::Upkeep))));
        assert_eq!(card.abilities[1].program, matched.abilities[1].program);
        assert_eq!(
            card.abilities[1].spec.trigger,
            matched.abilities[1].spec.trigger
        );
    }
}

/// The cast timing determines whether the entering permanent schedules
/// this separate program (rules 400.7, 603.7 and 514.3a).
pub(super) fn flash_cleanup(
    lowering: &mut Lowering,
    rider: &ir::Operand,
) -> Lowered<super::frame::NodeAbility> {
    use crate::{AbilityZone, TriggerControllerScope, TriggerStep};
    let ir::Operand::Program(program) = rider else {
        return Err(lowering.refuse(
            "Operand",
            rider,
            NodeCapability::Engine("flash cleanup with this program"),
        ));
    };
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("flash cleanup with several triggers"),
        ));
    };
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("flash cleanup at this time"),
        ));
    };
    let trigger = lowering.field("event", |lowering| {
        super::trigger::lower_event(lowering, event)
    })?;
    if trigger.spec.step != Some(TriggerStep::Cleanup)
        || trigger.spec.controller_scope != TriggerControllerScope::Any
        || !trigger.alternatives.is_empty()
    {
        return Err(lowering.refuse(
            "EventSpec",
            event.as_ref(),
            NodeCapability::Engine("flash cleanup at this boundary"),
        ));
    }
    if !matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Sacrifice { .. },
            ..
        }]
    ) {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("flash cleanup with this body"),
        ));
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    later.spell_permanent = Some(later.emitter.target(ValueType::Target));
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    Ok(super::group::triggered(
        trigger.spec,
        vec![AbilityZone::Battlefield],
        later.emitter.finish(ProgramKind::TriggerResolution),
    ))
}

#[test]
fn cleanup_flash_schedules_the_permanent_the_spell_became() {
    use super::frame::NodeAbility;
    use super::group::PartRole;
    use super::tests::audit;
    let text = "You may cast this spell as though it had flash. If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.";
    let rows = audit("Enchantment", text);
    let Some(NodeAbility::Group(group)) = &rows[0].lowered else {
        panic!("{:?}", rows[0].refusals)
    };
    let [permission, scheduled] = group.parts.as_slice() else {
        panic!("expected two programs")
    };
    assert_eq!(scheduled.role, PartRole::Scheduled);
    let NodeAbility::Static(permission) = &permission.ability else {
        panic!("timing restriction")
    };
    assert!(matches!(permission.program.operations.as_slice(), [
        Operation::EmitRestriction {kind:vizier_rules::RestrictionKind::FlashWithCleanupSacrifice,inputs}, Operation::Return
    ] if inputs.is_empty()));
    let NodeAbility::Triggered(trigger) = &scheduled.ability else {
        panic!("cleanup program")
    };
    assert_eq!(trigger.trigger.spec.step, Some(crate::TriggerStep::Cleanup));
    let program = &trigger.body.program;
    assert!(matches!(program.operations.as_slice(), [
        Operation::ApplyAction {kind:ActionKind::SacrificeObject,inputs,item_bound:1,..},
        Operation::Return
    ] if *inputs == program.parameters && inputs.len()==1));
}

#[test]
fn cleanup_flash_rejects_another_time_actor_or_permanent() {
    use ir::{DelayedStart, ObjectRef, PlayerRef, PlayerSet, TurnPoint};
    let permanent = || ObjectRef::Earlier {
        what: ir::EarlierObjects::SpellBecame,
        by: None,
    };
    let effect = |id, operation| ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(id),
            operation,
        }],
    };
    let accepts = |start, players, actor, object| {
        let instruction = ir::Operation::Sacrifice {
            players: PlayerSet::One(actor),
            objects: ir::ObjectSet::One(object),
            choose: None,
        };
        let delayed = ir::Operation::CreateDelayedTrigger {
            event: Box::new(ir::EventSpec::Turn {
                point: TurnPoint::CleanupStepBegins,
                players,
            }),
            start,
            expires: None,
            intervening_if: None,
            body: effect(1, instruction),
        };
        flash_cleanup(
            &mut Lowering::default(),
            &ir::Operand::Program(effect(0, delayed)),
        )
        .is_ok()
    };
    let actor = || PlayerRef::ControllerOf(Box::new(permanent()));
    assert!(accepts(
        DelayedStart::Immediately,
        PlayerSet::All,
        actor(),
        permanent()
    ));
    assert!(!accepts(
        DelayedStart::NextTurn,
        PlayerSet::All,
        actor(),
        permanent()
    ));
    assert!(!accepts(
        DelayedStart::Immediately,
        PlayerSet::One(PlayerRef::AbilityController),
        actor(),
        permanent()
    ));
    assert!(!accepts(
        DelayedStart::Immediately,
        PlayerSet::All,
        PlayerRef::AbilityController,
        permanent()
    ));
    assert!(!accepts(
        DelayedStart::Immediately,
        PlayerSet::All,
        actor(),
        ObjectRef::Source
    ));
}

/// A delayed move reads the identities created by the indicated batch.
/// It cannot include tokens made by another activation of the same source.
pub(crate) fn exile_created_at_end(operation: &ir::Operation, created: u32) -> bool {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::EndStepBegins
        }
    ) && matches!(body.instructions.as_slice(),[ir::Instruction::Effect{operation:ir::Operation::Move{
          objects:ir::ObjectSet::Created(receipt),
          destination:ir::MovementDestination::Exile{visibility:ir::ExileVisibility::FaceUp,arrival},
          qualifiers},..}] if receipt.0==created && created!=u32::MAX && qualifiers.is_empty() && arrival.counters.is_empty() && arrival.states.is_empty())
}

#[test]
fn choices_after_a_cost_or_sacrifice_keep_their_linked_programs() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut count = 0;
    for line in crate::published_test_sources::supported_source()
        .lines()
        .filter(|line| {
            line.contains("0c2a9131-f3d7-4f71-8bcc-3c169574b2e3")
                || line.contains("a7c96442-706b-4fd8-9b38-052872dafe58")
        })
    {
        let source: crate::CardSource = serde_json::from_str(line).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{} {:?}",
            source.name,
            compiler.audit_nodes(&source).unwrap()
        );
        let card = result.unwrap();
        let legacy = compiler.compile(&source, &rules).unwrap();
        for ability in &legacy.abilities {
            if ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::OfferCraftedCreatureAttacking
                            | ActionKind::CreationBatchWithDelayedEffect
                            | ActionKind::DiscardHand,
                        ..
                    }
                )
            }) {
                assert!(
                    card.abilities.iter().any(|a| a.program == ability.program),
                    "{:?}",
                    ability.program
                );
                count += 1;
            }
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
    assert_eq!(count, 3);
}

/// Rules 603.7b and 707.10. Register once, then copy the triggering spell
/// using the captured stack object. The copy can have new targets.
pub(super) fn copy_next_spell(program: &ir::Program) -> Option<super::NodeBody> {
    use ir::{Instruction::Effect, ObjectRef, Operation, PlayerRef, PlayerSet};
    let [
        Effect {
            operation:
                Operation::CreateTrigger {
                    event,
                    intervening_if: None,
                    announcement,
                    body,
                    duration: ir::Duration::EndOfTurn,
                    once: true,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells,
    } = event.as_ref()
    else {
        return None;
    };
    if !announcement.targets.is_empty()
        || announcement.modes.is_some()
        || !instant_or_sorcery(spells)
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::CopyOnStack {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    object: ObjectRef::EventSubject,
                    card: None,
                    exceptions,
                    times: ir::Expr::Constant(1),
                    targets: ir::NewTargets::May,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !exceptions.is_empty() {
        return None;
    }
    let mut cast = super::trigger::spec(
        crate::TriggerEventKind::SpellCast,
        crate::TriggerSubject::Any,
    );
    cast.controller_scope = crate::TriggerControllerScope::SourceController;
    cast.object_filter = Some(crate::TargetSpecPredicate::SpellCardTypes(vec![
        "Instant".into(),
        "Sorcery".into(),
    ]));
    let later = super::group::triggered(
        cast,
        vec![crate::AbilityZone::Battlefield],
        vizier_content_magic::casualty::copy_program(),
    );
    Some(super::NodeBody {
        scheduled: Some(Box::new(super::group::part(
            later,
            super::group::PartRole::Scheduled,
        ))),
        ..super::NodeBody::from_program(crate::compiler_schedule::lower_delayed_spell_cast(
            vizier_rules::DurationKind::UntilEndOfTurn,
        ))
    })
}

fn instant_or_sorcery(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::CardType;
    use oracle_ir_grammar::model::mtg_types::CardType::{Instant, Sorcery};
    matches!(filter, ir::ObjectFilter::AnyOf(types) if matches!(types.as_slice(),
        [CardType(Instant),CardType(Sorcery)] | [CardType(Sorcery),CardType(Instant)]))
}

/// Boundary triggers with no intervening condition, expiry or deferred start.
pub(crate) fn next_end_step(operation: &ir::Operation) -> Option<&ir::Program> {
    let (point, body) = turn_step_payload(operation)?;
    matches!(point, ir::TurnPoint::EndStepBegins).then_some(body)
}

pub(crate) fn turn_step_payload(
    operation: &ir::Operation,
) -> Option<(&ir::TurnPoint, &ir::Program)> {
    let (point, players, body) = turn_step_program(operation)?;
    matches!(players, ir::PlayerSet::All).then_some((point, body))
}

pub(crate) fn turn_step_program(
    operation: &ir::Operation,
) -> Option<(&ir::TurnPoint, &ir::PlayerSet, &ir::Program)> {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Turn { players, point } = event.as_ref() else {
        return None;
    };
    Some((point, players, body))
}

/// Only a source attack or block makes the event subject and the
/// scheduling source interchangeable. Capture that permanent once.
pub(super) fn source_combat(
    trigger: &super::trigger::NodeTrigger,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::NodeBody> {
    use crate::compiler_schedule as schedule;
    use crate::{
        TriggerEventKind::{AttackersDeclared, BecomesBlocking},
        TriggerSubject,
    };
    use ir::{
        Instruction::Effect, ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController,
        PlayerSet,
    };

    if !announcement.targets.is_empty()
        || announcement.modes.is_some()
        || !trigger.alternatives.is_empty()
        || trigger.captures.is_some()
        || !matches!(
            (
                trigger.spec.event,
                trigger.spec.additional_events.as_slice()
            ),
            (AttackersDeclared, [] | [BecomesBlocking]) | (BecomesBlocking, [])
        )
    {
        return None;
    }
    let mut expected = super::trigger::spec(trigger.spec.event, TriggerSubject::Source);
    expected
        .additional_events
        .clone_from(&trigger.spec.additional_events);
    if trigger.spec != expected {
        return None;
    }
    let [Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    let (ir::TurnPoint::CombatEnds, payload) = turn_step_payload(operation)? else {
        return None;
    };
    let [
        Effect {
            operation:
                Operation::Sacrifice {
                    objects: ObjectSet::One(ObjectRef::EventSubject | ObjectRef::Source),
                    players: PlayerSet::One(AbilityController),
                    choose: None,
                },
            ..
        },
        tail @ ..,
    ] = payload.instructions.as_slice()
    else {
        return None;
    };
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat);
    let (primary, linked) = if tail.is_empty() {
        (
            schedule::resolution::lower_boundary_only(
                schedule::resolution::Recipient::Source,
                boundary,
            )?,
            schedule::linked_controlled_sacrifice_program(),
        )
    } else {
        let [
            Effect {
                operation:
                    Operation::DealDamage {
                        source: ObjectRef::EventSubject,
                        amount: ir::Expr::Constant(amount),
                        recipients: ir::Recipients::Players(PlayerSet::One(AbilityController)),
                        preventable: true,
                        rider: None,
                        additional,
                    },
                ..
            },
        ] = tail
        else {
            return None;
        };
        if *amount <= 0 || !additional.is_empty() {
            return None;
        }
        (
            schedule::schedule_linked_program(boundary, crate::AbilityKind::Triggered),
            schedule::combat_sacrifice::sacrifice_controlled_source_then_damage(*amount),
        )
    };
    Some(super::NodeBody {
        scheduled: Some(Box::new(super::group::scheduled_part(
            crate::TriggerStep::EndOfCombat,
            linked,
        ))),
        ..super::NodeBody::from_program(primary)
    })
}

#[test]
fn cancellable_draw_step_uses_one_observed_player() {
    use super::bindings::EventPlayer;
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind": "DelayedUnlessPaid",
        "args": {
            "event": {"kind":"Term","args":{"family":"FutureTrigger","form":"AtTheBeginningOfPlayersNextDrawStep","operands":[{"kind":"Player","args":{"kind":"EventSubject"}}]}},
            "payer": {"kind":"EventSubject"},
            "mana": {"kind":"List","args":[{"kind":"Term","args":{"family":"ManaSymbol","form":"ManaCostGeneric","operands":[{"kind":"Integer","args":1}]}}]},
            "body": {"kind":"Program","args":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"LoseLife","args":{"players":{"kind":"One","args":{"kind":"EventSubject"}},"amount":{"kind":"Constant","args":1}}}}}]}}
        }
    })).unwrap();
    let make_scope = || Scope {
        resolution: Resolution::Triggered,
        event_player: EventPlayer::Available,
        ..Scope::default()
    };
    let mut scope = make_scope();
    scope.emitter.begin_body();
    unless_paid(&mut Lowering::default(), &mut scope, &operation).unwrap();
    let EventPlayer::Read(player) = scope.event_player else {
        panic!("event player")
    };
    let child = scope.scheduled.take().unwrap();
    let super::NodeAbility::Triggered(child) = child.ability else {
        panic!("delayed trigger")
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::Draw));
    assert_eq!(child.body.program.parameters.len(), 1);
    assert!(child.body.program.operations.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: vizier_rules::ProposalKind::LifeChange, inputs }
        if inputs.first() == child.body.program.parameters.first())));
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstScheduleBoundary { value, .. }
        if *value == ScheduleBoundaryKind::controller(ScheduleStep::Draw))));
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::ScheduleCancellableProgram, inputs, .. }
        if inputs.len() == 4 && inputs[2] == player)));

    let mut wrong = operation.clone();
    if let ir::Operation::DelayedUnlessPaid { payer, .. } = &mut wrong {
        *payer = ir::PlayerRef::AbilityController;
    } else {
        panic!("delayed operation")
    }
    assert!(unless_paid(&mut Lowering::default(), &mut make_scope(), &wrong).is_err());
    let mut wrong = operation.clone();
    if let ir::Operation::DelayedUnlessPaid { event, .. } = &mut wrong {
        **event = ir::Operand::Player(ir::PlayerRef::EventSubject);
    } else {
        panic!("delayed operation")
    }
    assert!(unless_paid(&mut Lowering::default(), &mut make_scope(), &wrong).is_err());
    let mut unavailable = make_scope();
    unavailable.event_player = EventPlayer::Unavailable;
    assert!(unless_paid(&mut Lowering::default(), &mut unavailable, &operation).is_err());
}

#[test]
fn delayed_end_step_token_keeps_its_definition_on_the_linked_program() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(
        "Creature",
        "{G}, Sacrifice this creature: Create a 1/1 green Insect creature token with flying named Butterfly at the beginning of the next end step.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.abilities.len(), 2);
    assert!(card.abilities[0].program.operations.iter().any(|op| matches!(op,
        Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::End))));
    assert!(
        card.abilities[1]
            .program
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::CreateToken,
                    ..
                }
            ))
    );
    assert_eq!(
        card.abilities[0].link.as_ref().unwrap().group,
        card.abilities[1].link.as_ref().unwrap().group
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_return_captures_the_source_and_refuses_other_windows() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{
                "result":u32::MAX,
                "operation":{"kind":"Move","args":{
                    "objects":{"kind":"One","args":{"kind":"Source"}},
                    "destination":{"OwnersHand":{"counters":[],"states":[]}},
                    "qualifiers":[]
                }}
            }}]}
        }
    }))
    .unwrap();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
        panic!("delay")
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    scope.emitter.begin_body();
    lower(&mut Lowering::default(), &mut scope, &operation, body).unwrap();
    let child = scope.scheduled.take().unwrap();
    let super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::End));
    assert!(child.body.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: vizier_rules::QueryKind::Owner,
            ..
        }
    )));
    let primary = scope.emitter.finish(ProgramKind::Resolution);
    assert!(primary.captures.iter().any(|capture| capture.tag
        == crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
        && capture.kind == vizier_rules::CaptureKind::SourceAtCreation
        && capture.value_type == ValueType::Object));
    assert!(primary.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            ..
        }
    )));
    let mut wrong = operation.clone();
    if let ir::Operation::CreateDelayedTrigger { start, .. } = &mut wrong {
        *start = ir::DelayedStart::NextTurn;
    } else {
        panic!("delay")
    }
    let ir::Operation::CreateDelayedTrigger { body, .. } = &wrong else {
        panic!("delay")
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: super::bindings::Bindings::with_source(),
        ..Scope::default()
    };
    assert!(lower(&mut Lowering::default(), &mut scope, &wrong, body).is_err());
}

#[cfg(test)]
#[test]
fn destruction_receipt_arms_the_original_combatants_reward() {
    use super::{CompilePath, tests::probe_source};
    use vizier_content_magic::{DELAYED_FOLLOWUP_LINK_ROLE, combat_destruction_followup};
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Enchant creature\nWhenever enchanted creature blocks or becomes blocked by a creature with toughness 3 or less, destroy the other creature at end of combat. At the beginning of the next end step, if that creature was destroyed this way, put a +1/+1 counter on the first creature.";
    let mut source = probe_source("Enchantment — Aura", text);
    source.keywords = vec!["Enchant".into()];
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        grammar.audit_nodes(&source)
    );
    let card = result.unwrap();
    let [_, observation, destroy, reward] = card.abilities.as_slice() else {
        panic!("expected observation, destruction and reward")
    };
    assert!(combat_destruction_followup::is_observation(
        &observation.program
    ));
    assert!(combat_destruction_followup::is_destruction(
        &destroy.program
    ));
    assert!(!destroy.intrinsic && !reward.intrinsic);
    assert_eq!(
        reward.link.as_ref().unwrap().role,
        DELAYED_FOLLOWUP_LINK_ROLE
    );
    let group = observation.link.as_ref().unwrap().group;
    for linked in [destroy, reward] {
        assert!(linked.spec.effects.is_empty());
        assert_eq!(linked.link.as_ref().unwrap().group, group);
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    assert!(
        catalog
            .abilities
            .iter()
            .any(|a| combat_destruction_followup::is_reward(&catalog, a))
    );
    source.oracle_text = Some(text.replace("a +1/+1 counter", "two +1/+1 counters"));
    assert!(grammar.compile(&source, &rules).is_err());
}

#[test]
fn captured_boundary_destruction_keeps_target_and_rejects_expiry() {
    fn operation() -> ir::Operation {
        serde_json::from_value(serde_json::json!({
            "kind":"CreateDelayedTrigger", "args":{
                "event":{"Turn":{"players":{"kind":"All"},"point":"CombatEnds"}},
                "start":"Immediately", "expires":null, "intervening_if":null,
                "body":{"instructions":[{"kind":"Effect","args":{
                    "result":u32::MAX, "operation":{"kind":"Destroy","args":{
                        "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
                        "regeneration":true
                    }}
                }}]}
            }
        })).unwrap()
    }
    fn scope() -> Scope {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        scope
    }
    let operation = operation();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
        panic!("delay")
    };
    let mut context = scope();
    lower(&mut Lowering::default(), &mut context, &operation, body).unwrap();
    let child = context.scheduled.take().unwrap();
    let super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(
        child.trigger.spec.step,
        Some(crate::TriggerStep::EndOfCombat)
    );
    assert_eq!(
        child.body.program,
        crate::compiler_schedule::linked_destroy_program(None, true)
    );
    let program = context.emitter.finish(ProgramKind::Resolution);
    assert!(program.captures.iter().any(|capture| capture.tag
        == crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
        && capture.kind == vizier_rules::CaptureKind::LockedTarget));
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat))));
    for (field, value) in [
        ("expires", serde_json::json!("EndOfTurn")),
        (
            "intervening_if",
            serde_json::json!({"kind":"PaymentChosen","args":0}),
        ),
    ] {
        let mut changed = serde_json::to_value(&operation).unwrap();
        changed["args"][field] = value;
        let changed: ir::Operation = serde_json::from_value(changed).unwrap();
        let ir::Operation::CreateDelayedTrigger { body, .. } = &changed else {
            panic!("delay")
        };
        assert!(lower(&mut Lowering::default(), &mut scope(), &changed, body).is_err());
    }
}

#[test]
fn captured_boundary_sacrifice_uses_the_objects_current_controller() {
    let operation: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"CreateDelayedTrigger", "args":{
            "event":{"Turn":{"players":{"kind":"All"},"point":"EndStepBegins"}},
            "start":"Immediately", "expires":null, "intervening_if":null,
            "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
                "kind":"Sacrifice","args":{
                    "players":{"kind":"One","args":{"kind":"ControllerOf","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
                    "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
                    "choose":null
                }
            }}}]}
        }
    })).unwrap();
    let make_scope = || {
        let mut scope = Scope {
            resolution: Resolution::Activated,
            final_step: true,
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, true);
        scope.emitter.begin_body();
        scope
    };
    let ir::Operation::CreateDelayedTrigger { body, .. } = &operation else {
        panic!("delay")
    };
    let mut context = make_scope();
    lower(&mut Lowering::default(), &mut context, &operation, body).unwrap();
    let child = context.scheduled.take().unwrap();
    let super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(child.trigger.spec.step, Some(crate::TriggerStep::End));
    assert!(child.body.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::SacrificeObject, inputs, .. }
        if inputs.as_slice() == child.body.program.parameters.as_slice())));
    let program = context.emitter.finish(ProgramKind::Resolution);
    assert!(program.captures.iter().any(|capture| capture.tag
        == crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
        && capture.kind == vizier_rules::CaptureKind::LockedTarget));
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstScheduleBoundary { value, .. } if *value == ScheduleBoundaryKind::any(ScheduleStep::End))));
    let mut changed = serde_json::to_value(&operation).unwrap();
    changed["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["players"] =
        serde_json::json!({"kind":"One","args":{"kind":"AbilityController"}});
    let changed: ir::Operation = serde_json::from_value(changed).unwrap();
    let ir::Operation::CreateDelayedTrigger { body, .. } = &changed else {
        panic!("delay")
    };
    let mut context = make_scope();
    lower(&mut Lowering::default(), &mut context, &changed, body).unwrap();
    let child = context.scheduled.take().unwrap();
    let super::NodeAbility::Triggered(child) = child.ability else {
        panic!("trigger")
    };
    assert_eq!(
        child.body.program,
        crate::compiler_schedule::linked_controlled_sacrifice_program()
    );
}

#[cfg(test)]
#[path = "delayed_tests.rs"]
mod tests;

fn control_loss_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    receipt: u32,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed control loss after a death"),
        )
    };
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        ..
    } = operation
    else {
        return Err(invalid(lowering));
    };
    if !scope.final_step
        || scope.scheduled.is_some()
        || !super::trigger::created_control_loss_source(event)
        || (if scope.scheduled_successor_payload {
            super::body::singleton_sacrifice_receipts(body)
        } else {
            super::body::sacrifice_receipts(body)
        })
        .as_deref()
            != Some(&[receipt])
    {
        return Err(invalid(lowering));
    }
    if scope.scheduled_successor_payload {
        let watcher = super::group::triggered(
            super::trigger::spec(
                crate::TriggerEventKind::ControllerChanged,
                crate::TriggerSubject::Source,
            ),
            vec![crate::AbilityZone::Battlefield],
            crate::compiler_schedule::control_loss_sacrifice_program(),
        );
        scope.scheduled = Some(Box::new(super::group::part(
            watcher,
            super::group::PartRole::ScheduledFollowup,
        )));
        scope.scheduled_successor_complete = true;
        return Ok(());
    }
    let ability = scope.ability();
    let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
    let program = vizier_content_magic::damage_history_return::return_program();
    if program.parameters.as_slice() != [ability, source]
        || !scope.emitter.emit_sole_program(program)
    {
        return Err(invalid(lowering));
    }
    let watcher = super::group::triggered(
        super::trigger::spec(
            crate::TriggerEventKind::ControllerChanged,
            crate::TriggerSubject::Source,
        ),
        vec![crate::AbilityZone::Battlefield],
        vizier_content_magic::damage_history_return::sacrifice_program(),
    );
    scope.scheduled = Some(Box::new(super::group::part(
        watcher,
        super::group::PartRole::Scheduled,
    )));
    scope.damage_death_complete = true;
    Ok(())
}

/// Join the independently lowered successor move and its receipt consumer to
/// the scheduler's predecessor, controller and ability operands.
fn scheduled_successor_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed return of a new graveyard card"),
        )
    };
    if scope.resolution != Resolution::Triggered
        || !scope.final_step
        || scope.extent == Extent::Branch
        || scope.scheduled.is_some()
        || !scope.emitter.body_is_empty()
    {
        return None;
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        scheduled_successor_payload: true,
        ..Scope::default()
    };
    later.emitter.begin_body();
    let mut probe = Lowering::default();
    if super::body::lower_program(&mut probe, &mut later, body).is_err()
        || !later.scheduled_successor_complete
        || !later.emitter.body_is_empty()
    {
        return None;
    }
    Some((|| {
        let followup = later.scheduled.take().ok_or_else(|| invalid(lowering))?;
        let mut child = super::group::scheduled_part(
            crate::TriggerStep::End,
            vizier_content_magic::zone_change_return::scheduled_battlefield_with_control_loss(),
        );
        let super::NodeAbility::Triggered(trigger) = &mut child.ability else {
            return Err(invalid(lowering));
        };
        trigger.body.scheduled = Some(followup);
        let predecessor = scope.emitter.parameter(ValueType::Object);
        let ability = scope.ability();
        let program = crate::compiler_schedule::scheduled_destroy_program(
            ScheduleBoundaryKind::any(ScheduleStep::End),
        );
        if program.parameters.as_slice() != [predecessor, ability]
            || !scope.emitter.emit_sole_program(program)
        {
            return Err(invalid(lowering));
        }
        scope.scheduled = Some(Box::new(child));
        scope.scheduled_successor_complete = true;
        Ok(())
    })())
}

fn target_attack(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    receipt: u32,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed attack trigger after a payment"),
        )
    };
    if !scope.final_step
        || scope.scheduled.is_some()
        || next_end_step(operation).is_none()
        || !super::delayed_activation::delayed_attack_history(body)
    {
        return Err(invalid(lowering));
    }
    let target = scope
        .bindings
        .target(0, 0)
        .ok_or_else(|| invalid(lowering))?
        .register;
    let program = crate::compiler_schedule::resolution::lower(
        crate::compiler_schedule::resolution::Recipient::Target,
        crate::compiler_schedule::resolution::Immediate::Rule(
            vizier_rules::CapturedRuleKind::AttackIfAble,
        ),
        crate::compiler_schedule::resolution::Registration::Boundary {
            boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
            activation_threshold: None,
        },
        vizier_rules::DurationKind::UntilEndOfTurn,
    )
    .ok_or_else(|| invalid(lowering))?;
    if !scope.emitter.target_attack_schedule(target, program) {
        return Err(invalid(lowering));
    }
    let program = crate::compiler_schedule::linked_destroy_program(
        Some(&crate::EffectCondition::ObjectDidNotAttackThisTurn),
        true,
    );
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::End,
        program,
    )));
    scope.target_mana_payment = Some((receipt, 3));
    Ok(())
}

fn schedule_aura_return(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
    host_result: u32,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed return of an attached Aura"),
        )
    };
    if !scope.final_step || scope.scheduled.is_some() || next_end_step(operation).is_none() {
        return Err(invalid(lowering));
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        aura_payload_host: Some(host_result),
        ..Scope::default()
    };
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    if body.instructions.len() != 1 || !later.aura_payload_seen || !later.emitter.program_is_empty()
    {
        return Err(invalid(lowering));
    }
    if !scope
        .emitter
        .install_unbound_sole_program(vizier_content_magic::delayed_aura_return::primary_program())
    {
        return Err(invalid(lowering));
    }
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::End,
        vizier_content_magic::delayed_aura_return::delayed_return_program(),
    )));
    scope.aura_schedule_complete = true;
    Ok(())
}

fn registered_attack(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    body: &ir::Program,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("delayed trigger of a registered turn"),
        )
    };
    if !scope.final_step || scope.scheduled.is_some() || next_end_step(operation).is_none() {
        return Err(invalid(lowering));
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        registration_turn_payload: true,
        ..Scope::default()
    };
    later.emitter.begin_body();
    lowering.field("body", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    let program = later.emitter.finish(ProgramKind::TriggerResolution);
    if !vizier_content_magic::registered_turn_nonattacker_destruction(&program) {
        return Err(invalid(lowering));
    }
    scope.scheduled = Some(Box::new(super::group::scheduled_part(
        crate::TriggerStep::End,
        program,
    )));
    let ability = scope.ability();
    let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: boundary,
        value: ScheduleBoundaryKind::any(ScheduleStep::End),
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ScheduleProgram));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ScheduleProgram,
        inputs: vec![ability, boundary],
        continuation_slot: None,
        item_bound: 1,
    });
    scope.registered_attack_player = None;
    Ok(())
}

#[cfg(test)]
#[path = "delayed_regeneration_control_tests.rs"]
mod regeneration_control_tests;

#[test]
fn a_named_player_and_the_caster_get_distinct_step_payloads() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source(
        "Instant",
        "Counter target spell. Its controller may draw up to two cards at the beginning of the next turn's upkeep.\nYou draw a card at the beginning of the next turn's upkeep.",
    );
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::CompilePath::Node);
    let card = result.unwrap();
    let [creator, first, second] = card.abilities.as_slice() else {
        panic!("a spell and two independent step abilities")
    };
    assert_ne!(first.ordinal, second.ordinal);
    assert_eq!(
        first.link.as_ref().unwrap().role,
        crate::AbilityLinkRole::Pair
    );
    assert_eq!(
        second.link.as_ref().unwrap().role,
        vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE
    );
    assert_eq!(
        first.link.as_ref().unwrap().group,
        second.link.as_ref().unwrap().group
    );
    let registered = creator
        .program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs,
                ..
            } = op
            {
                return Some(inputs.len());
            }
            None
        })
        .collect::<Vec<_>>();
    assert_eq!(registered, [2, 3]);
    let drawer = vizier_content_magic::event_parameter(
        &first.program,
        vizier_content_magic::EventRole::Player,
    )
    .unwrap();
    assert!(first.program.operations.iter().any(|op| matches!(op,
        Operation::Choose { player, kind: vizier_rules::DecisionKind::Branch, .. } if *player == drawer)));
    assert!(second.program.captures.is_empty());
    assert!(
        !second
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Choose { .. }))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
