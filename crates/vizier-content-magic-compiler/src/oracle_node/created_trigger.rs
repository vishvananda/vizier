//! Resolution-created event subscriptions. Their subjects are fixed when
//! the creating ability resolves, rather than announced again by the trigger.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, DurationKind, Operation, ProgramKind, ValueType};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{body, group, trigger};

/// Lower created subscriptions only where the runtime provides the exact
/// event and linked-program bindings required by the payload.
pub(crate) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let Some(result) = marked_land_cleanup(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = spell_cast_counter(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = control_loss(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = reciprocal_departure(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = departure(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = unblocked_combat(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = unblocked_target(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = unblocked_controlled(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = blocking_pump(lowering, scope, operation) {
        return result;
    }
    if let Some(result) = combat_pair_keyword(lowering, scope, operation) {
        return result;
    }
    // Every other event is lowered by the ordinary triggered-ability
    // owners.
    watch::lower(lowering, scope, operation)
}

/// Bind a created pair observer to the independently lowered keyword payload.
fn combat_pair_keyword(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    if !super::super::event_pair::created_source_creature_pair(event) {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("created trigger for a combat pair with these operands"),
            )
        };
        if !scope.declined_combat_payment
            || scope.resolution != Resolution::Triggered
            || scope.triggered_mode
            || !scope.final_step
            || !scope.emitter.empty_optional_body()
            || scope.scheduled.is_some()
            || !scope.continuous.is_empty()
            || scope.bindings.announces()
            || !matches!(duration, ir::Duration::EndOfCombat)
            || *once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
        {
            return Err(invalid(lowering));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            pair_keyword_payload: true,
            ..Scope::default()
        };
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            body::lower_program(lowering, &mut later, payload)
        })?;
        let keyword = later.pair_keyword.ok_or_else(|| invalid(lowering))?;
        // The catalog must hold the keyword that the companion grants.
        scope.keywords.push(keyword);
        if !later.emitter.program_is_empty()
            || later.scheduled.is_some()
            || !later.continuous.is_empty()
        {
            return Err(invalid(lowering));
        }
        let mut spec = trigger::spec(
            crate::TriggerEventKind::BecomesBlocking,
            crate::TriggerSubject::Source,
        );
        spec.additional_events
            .push(crate::TriggerEventKind::BecomesBlocked);
        let child = group::triggered(
            spec,
            vec![crate::AbilityZone::Battlefield],
            vizier_content_magic::combat_pair_keyword::resolution(keyword.runtime_tag()),
        );
        scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
        scope
            .continuous
            .push(crate::compiler_continuous_effect::captured_keyword_contribution());
        for capture in crate::compiler_continuous_effect::captured_keyword_captures() {
            scope.emitter.capture(capture);
        }
        let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
        let ability = scope.ability();
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfCombat,
        });
        let target = super::super::objects::as_target(scope, source);
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, target, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        scope.combat_pair_scheduled = true;
        Ok(())
    })())
}

/// Bind the subscription and its independently read removal operand to the
/// existing recurring cleanup action. The action owns its delayed payload.
fn marked_land_cleanup(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    if !super::super::event_subject::controller_upkeep(event)
        || !matches!(duration, ir::Duration::Indefinite)
        || *once
    {
        return None;
    }
    let counter = body::marked_land_cleanup_fact(payload)?;
    Some((|| {
        if scope.resolution != Resolution::Triggered
            || scope.extent == Extent::Branch
            || !scope.final_step
            || !scope.emitter.body_is_empty()
            || scope.scheduled.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
            || intervening_if.is_some()
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("recurring counter cleanup with these operands"),
            ));
        }
        let counter = scope.emitter.constant(counter.runtime_tag());
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateMarkedLandCounterCleanup,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateMarkedLandCounterCleanup,
            inputs: vec![counter],
            continuation_slot: None,
            item_bound: 1,
        });
        Ok(())
    })())
}

/// The scheduler's blocker binding supplies each blocker as the payload's
/// source. Its producer requires the precise untap program and captures.
fn blocking_pump(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Blocks,
            objects: ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature
            )
        }
    ) {
        return None;
    }
    // Only an untap of the same resolution needs the joint program. Every
    // other block trigger is an ordinary created watcher.
    scope.block_untap.as_ref()?;
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("block trigger after an untap with other operands"),
            )
        };
        if scope.resolution != Resolution::Spell
            || scope.extent == Extent::Branch
            || !scope.final_step
            || scope.scheduled.is_some()
            || !matches!(duration, ir::Duration::EndOfTurn)
            || *once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
            || !scope.continuous.is_empty()
        {
            return Err(invalid(lowering));
        }
        let (selector, untap_program) =
            *scope.block_untap.take().ok_or_else(|| invalid(lowering))?;
        if scope.emitter.clone().finish(ProgramKind::Resolution) != untap_program {
            return Err(invalid(lowering));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            block_pump: Some(false),
            ..Scope::default()
        };
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            body::lower_program(lowering, &mut later, payload)
        })?;
        if later.block_pump != Some(true)
            || !later.emitter.program_is_empty()
            || later.scheduled.is_some()
            || !later.continuous.is_empty()
        {
            return Err(invalid(lowering));
        }
        let mut program =
            crate::compiler_schedule::plan::untap_then_combat_block_schedule(&selector)
                .ok_or_else(|| invalid(lowering))?;
        program.captures = crate::compiler_continuous_effect::source_pump_captures();
        let mut emitter = super::super::emit::Emitter::default();
        for parameter in &program.parameters {
            if emitter.parameter(parameter.value_type) != *parameter {
                return Err(invalid(lowering));
            }
        }
        if !emitter.emit_sole_program(program) {
            return Err(invalid(lowering));
        }
        scope.emitter = emitter;
        scope
            .continuous
            .push(crate::compiler_continuous_effect::source_pump_contribution());
        let payload = crate::compiler_continuous_effect::source_pump_resolution(
            &crate::NumberExpr::Constant(0),
            &crate::NumberExpr::Constant(1),
            crate::EffectDuration::UntilEndOfTurn,
            ProgramKind::TriggerResolution,
        );
        let spec = trigger::spec(
            crate::TriggerEventKind::BecomesBlocking,
            crate::TriggerSubject::Source,
        );
        let child = group::triggered(spec, vec![crate::AbilityZone::Battlefield], payload);
        let mut part = group::part(child, group::PartRole::Scheduled);
        part.duration = Some(crate::EffectDuration::UntilEndOfTurn);
        scope.scheduled = Some(Box::new(part));
        Ok(())
    })())
}

/// Bind the watched target once. Both combat payloads use the same
/// subscription and a child with a distinct resolution contract.
fn unblocked_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    use super::super::bindings::DelayedCombatFact as Fact;
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    let (slot, index) = trigger::created_unblocked_target(event)?;
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("created unblocked trigger with these operands"),
            )
        };
        if !matches!(duration, ir::Duration::EndOfTurn)
            || *once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
            || scope.resolution != Resolution::Activated
            || scope.extent == Extent::Branch
            || !scope.final_step
            || scope.scheduled.is_some()
            || !scope.bindings.single_permanent_target()
            || (slot, index) != (0, 0)
        {
            return Err(invalid(lowering));
        }
        let target = scope
            .bindings
            .target(slot, index)
            .filter(|target| target.permanent)
            .ok_or_else(|| invalid(lowering))?
            .register;
        if !scope.emitter.validated_target_prefix(target) {
            return Err(invalid(lowering));
        }
        let facts = lowering
            .field("body", |_| body::delayed_combat_facts(payload))
            .ok_or_else(|| invalid(lowering))?;
        let mut spec = trigger::spec(
            crate::TriggerEventKind::AttackerUnblocked,
            crate::TriggerSubject::CombatAttacker,
        );
        spec.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ]));
        let rule = Fact::NoCombatAssignment { slot, index };
        let (program, optional) = if let [assignment, Fact::SourceCounter(counter)] =
            facts.as_slice()
            && *assignment == rule
        {
            (
                crate::compiler_combat_partition::targeted_unblocked_counter_program(*counter),
                false,
            )
        } else if let [
            Fact::OptionalAction { result, action },
            Fact::PaymentChoice {
                result: tested,
                paid,
                declined,
            },
        ] = facts.as_slice()
            && result == tested
            && declined.is_empty()
            && action.as_slice() == [Fact::GainLifePower { slot, index }]
            && paid.as_slice() == [rule]
        {
            spec.controller_scope = crate::TriggerControllerScope::Any;
            (crate::compiler_delayed_life_gain::trigger_program(), true)
        } else {
            return Err(invalid(lowering));
        };
        let mut child = group::triggered(spec, vec![crate::AbilityZone::Battlefield], program);
        if let super::super::NodeAbility::Triggered(trigger) = &mut child {
            trigger.trigger.optional_resolution = optional;
        }
        scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
        let ability = scope.ability();
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        });
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, target, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        Ok(())
    })())
}

/// Two independently lowered subscriptions can share the deployed paired
/// observer only when each sacrifices the opposite captured incarnation.
fn reciprocal_departure(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects: ir::ObjectFilter::SameObject(watched),
    } = event.as_ref()
    else {
        return None;
    };
    let (watching_source, slot, index) = if matches!(watched, ir::ObjectRef::Source) {
        (true, 0, 0)
    } else if let ir::ObjectRef::Target { slot, index } = watched {
        (false, slot.0, *index)
    } else {
        return None;
    };
    if scope.departure_pair.is_none() && scope.final_step {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("two departure triggers with these operands"),
            )
        };
        if !matches!(duration, ir::Duration::EndOfTurn)
            || *once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
            || scope.resolution != Resolution::Activated
            || scope.extent == Extent::Branch
            || scope.scheduled.is_some()
            || !scope.bindings.single_permanent_target()
            || !scope.bindings.has_source()
            || slot != 0
            || index != 0
        {
            return Err(invalid(lowering));
        }
        let target = scope
            .bindings
            .target(slot, index)
            .filter(|target| target.permanent)
            .ok_or_else(|| invalid(lowering))?
            .register;
        let mut later = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let captured = later.emitter.parameter(ValueType::Target);
        later.departure_payload = Some(captured);
        if watching_source {
            later.bindings.bind_target(slot, index, captured, true);
        } else {
            later.bindings.bind_captured_source(captured);
        }
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            body::lower_program(lowering, &mut later, payload)
        })?;
        let program = later.emitter.finish(ProgramKind::TriggerResolution);
        if !later.departure_controller_sacrifice
            || program.parameters.as_slice() != [captured]
            || program.operations.as_slice() != [Operation::Return]
            || !program.captures.is_empty()
        {
            return Err(invalid(lowering));
        }
        if let Some((first_source, first_slot, first_index)) = scope.departure_pair.take() {
            if !scope.final_step
                || first_source == watching_source
                || (first_slot, first_index) != (slot, index)
                || scope.continuous.is_empty()
                || scope.continuous.iter().any(|program| {
                    program.captures.as_slice()
                        != [vizier_rules::CaptureSpec {
                            tag: 0,
                            kind: vizier_rules::CaptureKind::LockedTarget,
                            value_type: ValueType::Target,
                        }]
                })
                || !scope.emitter.paired_departure(target)
            {
                return Err(invalid(lowering));
            }
            for program in &mut scope.continuous {
                program.captures[0].tag = crate::compiler_schedule::DELAYED_TARGET_CAPTURE;
            }
            let mut spec = trigger::spec(
                crate::TriggerEventKind::ZoneChange,
                crate::TriggerSubject::Any,
            );
            spec.from_zone = Some(crate::AbilityZone::Battlefield);
            spec.to_zone = Some(crate::AbilityZone::Any);
            let child = group::triggered(
                spec,
                vec![crate::AbilityZone::Battlefield],
                crate::compiler_schedule::linked_sacrifice_both_program(),
            );
            scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
        } else {
            scope.departure_pair = Some((watching_source, slot, index));
        }
        Ok(())
    })())
}

/// Finish a single independently lowered departure when the next instruction
/// is not a second departure. The payload was checked when it was bound.
pub(crate) fn finish_departure(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let Some((watching_source, slot, index)) = scope.departure_pair.take() else {
        return Ok(());
    };
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("departure trigger with these operands"),
        )
    };
    if scope.scheduled.is_some() || !scope.emitter.public_departure_prefix() {
        return Err(invalid(lowering));
    }
    let target = scope
        .bindings
        .target(slot, index)
        .filter(|target| target.permanent)
        .ok_or_else(|| invalid(lowering))?
        .register;
    let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
    let tag = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
    let previous_target = scope.emitter.only_locked_target_capture(tag, target);
    if !(scope.emitter.has_no_captures() || previous_target) {
        return Err(invalid(lowering));
    }
    let (payload, kind) = if watching_source || previous_target {
        (
            if watching_source {
                target
            } else {
                super::super::objects::as_target(scope, source)
            },
            vizier_rules::CaptureKind::LockedTarget,
        )
    } else {
        (source, vizier_rules::CaptureKind::SourceAtCreation)
    };
    if scope.emitter.capture_available(tag) {
        scope.emitter.capture(vizier_rules::CaptureSpec {
            tag,
            kind,
            value_type: payload.value_type,
        });
    }
    if !watching_source || !previous_target {
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value: payload,
        });
    }
    let observed = if watching_source {
        super::super::objects::as_target(scope, source)
    } else {
        target
    };
    let ability = scope.ability();
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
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
    let mut spec = trigger::spec(
        crate::TriggerEventKind::ZoneChange,
        crate::TriggerSubject::Any,
    );
    spec.from_zone = Some(crate::AbilityZone::Battlefield);
    scope.scheduled = Some(Box::new(group::part(
        group::triggered(
            spec,
            vec![crate::AbilityZone::Battlefield],
            crate::compiler_schedule::linked_controlled_sacrifice_program(),
        ),
        group::PartRole::Scheduled,
    )));
    Ok(())
}

/// A departure subscription fixes both the watched incarnation and the
/// other permanent at registration. The runtime supplies the latter to the
/// linked program; it must never follow a card into its next incarnation.
/// The event destination is the incarnation in the graveyard. A later
/// move may only exile that specific incarnation (rules 400.7 and 603.7c).
fn moves_successor_to_exile(payload: &ir::Program) -> bool {
    let [ir::Instruction::Effect { operation, .. }] = payload.instructions.as_slice() else {
        return false;
    };
    matches!(operation,ir::Operation::Move {
        objects:ir::ObjectSet::One(ir::ObjectRef::EventDestination),
        destination:ir::MovementDestination::Exile{visibility:ir::ExileVisibility::FaceUp,arrival},
        qualifiers,
    } if qualifiers.is_empty() && arrival.states.is_empty() && arrival.counters.is_empty())
}

/// Destroy or sacrifice the announced target of the creating ability.
fn acts_on_target(payload: &ir::Program) -> bool {
    let [ir::Instruction::Effect { operation, .. }] = payload.instructions.as_slice() else {
        return false;
    };
    matches!(
        operation,
        ir::Operation::Destroy {
            objects: ir::ObjectSet::One(ir::ObjectRef::Target { .. }),
            ..
        } | ir::Operation::Sacrifice {
            objects: ir::ObjectSet::One(ir::ObjectRef::Target { .. }),
            ..
        }
    )
}

fn departure(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    let (watched, to_zone) = if let ir::EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects: ir::ObjectFilter::SameObject(object),
    } = event.as_ref()
    {
        (object, None)
    } else if let ir::EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::SameObject(object),
    } = event.as_ref()
    {
        (object, Some(crate::AbilityZone::Graveyard))
    } else {
        return None;
    };
    let watching_source = matches!(watched, ir::ObjectRef::Source);
    let target_index = if let ir::ObjectRef::Target { slot, index } = watched {
        Some((slot.0, *index))
    } else if watching_source {
        Some((0, 0))
    } else {
        None
    }?;
    // The created-trigger form records the watched object only. A payload
    // that acts on a second object of the creation, or on the exact card that
    // a death put into the graveyard, keeps its linked program.
    let successor = !watching_source
        && to_zone == Some(crate::AbilityZone::Graveyard)
        && moves_successor_to_exile(payload);
    if !(successor || watching_source && acts_on_target(payload)) {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("departure trigger with these operands"),
            )
        };
        if !matches!(duration, ir::Duration::EndOfTurn)
            || *once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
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
            .target(target_index.0, target_index.1)
            .filter(|target| target.permanent)
            .ok_or_else(|| invalid(lowering))?
            .register;
        let source = scope.source_object().ok_or_else(|| invalid(lowering))?;
        let payload_tag = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
        let previous_target = scope
            .emitter
            .only_locked_target_capture(payload_tag, target);
        if !(scope.emitter.has_no_captures() || previous_target) {
            return Err(invalid(lowering));
        }
        let program = if successor {
            crate::compiler_schedule::linked_successor_exile_program()
        } else {
            let mut later = Scope {
                resolution: Resolution::Triggered,
                ..Scope::default()
            };
            let captured = later.emitter.parameter(ValueType::Target);
            later.departure_payload = Some(captured);
            later
                .bindings
                .bind_target(target_index.0, target_index.1, captured, true);
            later.emitter.begin_body();
            lowering.field("body", |lowering| {
                body::lower_program(lowering, &mut later, payload)
            })?;
            let sacrifice = later.departure_controller_sacrifice;
            let mut program = later.emitter.finish(ProgramKind::TriggerResolution);
            if sacrifice {
                if program.parameters.as_slice() != [captured]
                    || program.operations.as_slice() != [Operation::Return]
                    || !program.captures.is_empty()
                {
                    return Err(invalid(lowering));
                }
                // The deployed payload keeps the original ability controller
                // and filters the captured object by its controller at resolution.
                program = crate::compiler_schedule::linked_controlled_sacrifice_program();
            }
            // The catalog and runtime accept these single-object destruction
            // and controller-checked sacrifice payloads.
            if program != crate::compiler_schedule::linked_destroy_program(None, true)
                && program != crate::compiler_schedule::linked_destroy_program(None, false)
                && program != crate::compiler_schedule::linked_controlled_sacrifice_program()
            {
                return Err(invalid(lowering));
            }
            program
        };
        if scope.emitter.capture_available(payload_tag) {
            scope.emitter.capture(vizier_rules::CaptureSpec {
                tag: payload_tag,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: target.value_type,
            });
        }
        // A preceding continuous effect has already copied the same target.
        if !previous_target {
            scope.emitter.push(Operation::Capture {
                capture_tag: payload_tag,
                value: target,
            });
        }
        if successor {
            // Keep the registered subject separate from the locked object
            // read by the linked payload, even when both name one target.
            let tag = crate::compiler_schedule::DELAYED_TARGET_CAPTURE;
            scope.emitter.capture(vizier_rules::CaptureSpec {
                tag,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: tag,
                value: target,
            });
        }
        let observed = if watching_source {
            super::super::objects::as_target(scope, source)
        } else {
            target
        };
        let ability = scope.ability();
        let lifetime = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: lifetime,
            value: DurationKind::UntilEndOfTurn,
        });
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, observed, lifetime],
            continuation_slot: None,
            item_bound: 1,
        });
        let mut spec = trigger::spec(
            crate::TriggerEventKind::ZoneChange,
            crate::TriggerSubject::Any,
        );
        spec.from_zone = Some(crate::AbilityZone::Battlefield);
        spec.to_zone = to_zone;
        scope.scheduled = Some(Box::new(group::part(
            group::triggered(spec, vec![crate::AbilityZone::Battlefield], program),
            group::PartRole::Scheduled,
        )));
        Ok(())
    })())
}

/// The runtime retains the watched incarnation separately from the captured
/// payload. Its catalog admission currently accepts a straight-line producer
/// with public object captures, and a one-shot loss-of-control subscription.
fn control_loss(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    let (slot, index) = trigger::created_control_loss_target(event)?;
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("created trigger for a loss of control with these operands"),
            )
        };
        if !matches!(duration, ir::Duration::Indefinite)
            || !*once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
            || !matches!(scope.resolution, Resolution::Activated | Resolution::Spell)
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
            .target(slot, index)
            .filter(|target| target.permanent)
            .ok_or_else(|| invalid(lowering))?
            .register;
        // A preceding contribution can share its locked target with this
        // observer. The only other admitted slot is the public controller
        // of the effect. Both are copied into the registration in tag order.
        let capture_tag = crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE;
        let existing = scope
            .emitter
            .only_locked_target_capture(capture_tag, target)
            || scope.emitter.target_and_controller_captures(target);
        if !existing && (!scope.emitter.has_no_captures() || !scope.emitter.body_is_empty()) {
            return Err(invalid(lowering));
        }
        // The runtime binds this capture as the event subject. Other payload
        // bindings require their own recipient and catalog proof.
        if !matches!(
            payload.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::SetTapped {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    ..
                },
                ..
            }]
        ) {
            return Err(invalid(lowering));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        later.event_subject = Some(later.emitter.parameter(ValueType::Target));
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            body::lower_program(lowering, &mut later, payload)
        })?;
        let program = later.emitter.finish(ProgramKind::TriggerResolution);
        let spec = trigger::spec(
            crate::TriggerEventKind::ControllerChanged,
            crate::TriggerSubject::Any,
        );
        let child = group::triggered(spec, vec![crate::AbilityZone::Battlefield], program);
        scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
        if !existing {
            scope.emitter.capture(vizier_rules::CaptureSpec {
                tag: capture_tag,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag,
                value: target,
            });
        }
        let ability = scope.ability();
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::Permanent,
        });
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, target, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        Ok(())
    })())
}

/// A source-bound spell-cast watcher uses the runtime's capture-free spell
/// subscription. Its linked program receives the creating source as a target;
/// it does not receive the spell as that source (603.7).
fn spell_cast_counter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::EndOfTurn,
        announcement,
        body,
        intervening_if: None,
        once: false,
    } = operation
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells: ir::ObjectFilter::Color(color),
    } = event.as_ref()
    else {
        return None;
    };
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
            kind,
            amount: ir::Expr::Constant(amount),
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    if !matches!(
        kind,
        oracle_ir::counter::CounterKind::PowerToughness(1, 1)
            | oracle_ir::counter::CounterKind::PowerToughness(-1, -1)
    ) || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount)
    {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("spell cast trigger of the source with these operands"),
            )
        };
        if announcement.modes.is_some()
            || !announcement.targets.is_empty()
            || scope.resolution != Resolution::Activated
            || scope.extent != Extent::Whole
            || scope.bindings.announces()
            || scope.scheduled.is_some()
            || !scope.emitter.body_is_empty()
        {
            return Err(invalid(lowering));
        }
        let color =
            super::super::vocabulary::color(lowering, color)?.ok_or_else(|| invalid(lowering))?;
        let counter = super::super::vocabulary::counter_kind(lowering, kind)?;
        let mut later = Scope::default();
        let source = later.emitter.parameter(ValueType::Target);
        later.emitter.begin_body();
        let amount = later.emitter.constant(*amount);
        let counter = later.emitter.constant(counter.runtime_tag());
        super::super::operation::propose(
            &mut later,
            vizier_rules::ProposalKind::CounterChange,
            Capability::CounterChangeProposal,
            &[source, counter, amount],
        );
        let mut spec = trigger::spec(
            crate::TriggerEventKind::SpellCast,
            crate::TriggerSubject::Any,
        );
        spec.controller_scope = crate::TriggerControllerScope::SourceController;
        spec.object_filter = Some(crate::TargetSpecPredicate::spell_color(color));
        let child = group::triggered(
            spec,
            vec![crate::AbilityZone::Battlefield],
            later.emitter.finish(ProgramKind::TriggerResolution),
        );
        scope.source_object().ok_or_else(|| invalid(lowering))?;
        scope.ability();
        if !scope
            .emitter
            .emit_sole_program(crate::compiler_schedule::lower_delayed_spell_cast(
                DurationKind::UntilEndOfTurn,
            ))
        {
            return Err(invalid(lowering));
        }
        scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
        Ok(())
    })())
}

#[path = "watched_player.rs"]
mod watched_player;

#[path = "created_watch.rs"]
mod watch;
pub(in crate::oracle_node) use watch::{Watched, waiting};

#[cfg(test)]
#[path = "created_trigger_general_tests.rs"]
mod general_tests;

#[cfg(test)]
#[path = "created_nesting_tests.rs"]
mod nesting_tests;

#[cfg(test)]
#[path = "created_trigger_tests.rs"]
mod tests;
/// Register the controlled attacker observer once the independently lowered
/// target, optional action and receipt supply the runtime's exact operands.
fn unblocked_controlled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    use super::super::bindings::DelayedCombatFact as Fact;
    let ir::Operation::CreateTrigger {
        event,
        duration,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    if !trigger::created_controlled_unblocked(event) {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine(
                    "created unblocked trigger of controlled creatures with these operands",
                ),
            )
        };
        if !matches!(duration, ir::Duration::EndOfTurn)
            || *once
            || intervening_if.is_some()
            || scope.resolution != Resolution::Spell
            || scope.extent == Extent::Branch
            || !scope.final_step
            || !scope.emitter.program_is_empty()
            || scope.scheduled.is_some()
            || super::super::targets::single_target(announcement).is_none()
        {
            return Err(invalid(lowering));
        }
        let mut target_scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let targets = super::super::targets::lower_announcement(
            lowering,
            &mut target_scope,
            announcement,
            false,
        )?;
        if targets
            != vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )]
        {
            return Err(invalid(lowering));
        }
        let facts = body::delayed_combat_facts(payload).ok_or_else(|| invalid(lowering))?;
        if !matches!(facts.as_slice(), [
            Fact::OptionalAction { result, action },
            Fact::PaymentChoice { result: tested, paid, declined },
        ] if result == tested && action.as_slice() == [Fact::EventSubjectPowerDamage { slot: 0, index: 0 }]
            && paid.as_slice() == [Fact::EventSubjectNoCombatAssignment] && declined.is_empty())
        {
            return Err(invalid(lowering));
        }
        let mut spec = trigger::spec(
            crate::TriggerEventKind::AttackerUnblocked,
            crate::TriggerSubject::CombatAttacker,
        );
        spec.controller_scope = crate::TriggerControllerScope::SourceController;
        spec.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ]));
        let mut child = group::triggered(
            spec,
            vec![crate::AbilityZone::Battlefield],
            vizier_content_magic::attached_combat_power_damage_program(),
        );
        if let super::super::NodeAbility::Triggered(child) = &mut child {
            child.trigger.optional_resolution = true;
            child.body.targets = targets;
        }
        scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
        let ability = scope.ability();
        let controller = scope.controller();
        let subject = scope.emitter.register(ValueType::Target);
        scope.emitter.push(Operation::AsTarget {
            out: subject,
            input: controller,
        });
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        });
        scope.emitter.require(Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        ));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs: vec![ability, subject, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        Ok(())
    })())
}

/// The engine arms combat observers when the spell resolves, once for
/// each unblocked attacker until combat ends. There is no delayed action
/// instruction or target parameter on the creating spell.
fn unblocked_combat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::EndOfCombat,
        announcement,
        body: payload,
        intervening_if,
        once,
    } = operation
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        ir::EventSpec::Object {
            event: ir::ObjectEvent::AttacksAndIsNotBlocked,
            objects: ir::ObjectFilter::CardType(
                oracle_ir_grammar::model::mtg_types::CardType::Creature
            ),
        }
    ) {
        return None;
    }
    Some((|| {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("combat trigger of a resolved spell with these operands"),
            )
        };
        if scope.resolution != Resolution::Spell
            || !scope.whole_step
            || !scope.final_step
            || scope.scheduled.is_some()
            || scope.bindings.announces()
            || *once
            || intervening_if.is_some()
            || announcement.modes.is_some()
            || !announcement.targets.is_empty()
        {
            return Err(invalid(lowering));
        }
        let mut later = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        later.unblocked_attacker = Some(later.emitter.parameter(ValueType::Object));
        later.emitter.begin_body();
        lowering.field("body", |lowering| {
            body::lower_program(lowering, &mut later, payload)
        })?;
        let program = later.emitter.finish(ProgramKind::TriggerResolution);
        if later.scheduled.is_some()
            || !later.continuous.is_empty()
            || program != crate::compiler_triggers::lowering::unblocked_attacker_program()
        {
            return Err(invalid(lowering));
        }
        let spec = trigger::spec(
            crate::TriggerEventKind::AttackerUnblocked,
            crate::TriggerSubject::CombatAttacker,
        );
        let child = group::triggered(spec, vec![crate::AbilityZone::Battlefield], program);
        // Resolved spells register observers from the printed face.
        // An internal or linked ability cannot supply this capture.
        scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Printed)));
        Ok(())
    })())
}
