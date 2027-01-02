//! Check the runtime parameter order and event captures for triggered programs.
use super::super::{event_subject, group, sequence, trigger};
use super::{
    Frame, Lowered, Lowering, NodeAbility, NodeBody, NodeCapability, Operation, Program,
    Resolution, Scope, TYPE, ir, resume, supplies_defender,
};

/// A damage trigger can depend on the attached object even when the payload
/// only acts on its source or the player damaged by the host.
pub(super) fn observes_host_damage(trigger: &trigger::NodeTrigger, program: &Program) -> bool {
    use crate::TriggerSubject;
    trigger.spec.subject == TriggerSubject::DamagedAttachedObject
        || (trigger.spec.subject == TriggerSubject::AttachedObject
            && trigger.captures.as_deref() == Some(&[crate::TriggerCapture::DefendingPlayer]))
        || (trigger.spec.subject == TriggerSubject::AttachedCombatDamageRecipient
            && vizier_content_magic::optional_basic_land_search::tapped(program).is_some())
}

pub(super) fn bind_event_subject(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &NodeBody,
    guarded: bool,
    modal: bool,
) -> Lowered<()> {
    if body.activated_stack_read && (guarded || modal) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("activated stack ability"),
        ));
    }
    if body.exploit_read {
        if event_subject::Role::of(trigger) != event_subject::Role::OtherControlledDeath
            || guarded
            || modal
            || !body.targets.is_empty()
            || body.event_successor_read
            || !vizier_content_magic::exploit::has_death_haste(&body.program)
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("exploit death observation"),
            ));
        }
        trigger.captures = Some(vec![crate::TriggerCapture::ExploitedBySource]);
    }
    if body.event_successor_read {
        trigger.captures = Some(vec![crate::TriggerCapture::ZoneChangeSuccessor]);
    }
    if event_subject::Role::of(trigger) == event_subject::Role::StateGroup {
        if guarded
            || modal
            || trigger.spec.intervening_condition.is_some()
            || !body.targets.is_empty()
            || body.program != vizier_content_magic::captured_set_sacrifice::program()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("a set of permanents of an event beside other inputs"),
            ));
        }
        trigger.captures = Some(Vec::new());
    }
    if event_subject::Role::of(trigger) == event_subject::Role::ExploitedCreature {
        // The observation stores the exploited creature. The engine gives
        // it to one payoff; the object input of every other payoff is its
        // source, so such a payoff must not read the event's creature.
        let reads_exploited = body.program
            != vizier_content_magic::exploit::return_smaller_program()
            && (body.observed_permanent.is_some() || body.event_successor_read);
        if guarded
            || trigger.spec.intervening_condition.is_some()
            || trigger.spec.observation_condition.is_some()
            || body.modes.is_some()
            || reads_exploited
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("exploit event resolution inputs"),
            ));
        }
        trigger.captures = Some(Vec::new());
    }
    // Each split subscription has the same source and controller. Neither
    // supplies an event player to a mode; do not infer the attack defender
    // from a mode's player parameter when linking the catalog.
    if modal && !trigger.alternatives.is_empty() {
        trigger.captures = Some(Vec::new());
    }
    Ok(())
}

/// The one contract of a condition on how long the source was controlled.
fn check_acquisition_history(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
    body: &NodeBody,
) -> Lowered<()> {
    use crate::TriggerEventKind;
    // The deployed cursor binds the original source and controller only
    // for this condition/resolution contract. Verify the emitted program,
    // rather than inferring it from a neighboring syntax node.
    let amount = if let [
        Operation::Query { .. },
        Operation::If {
            else_operations, ..
        },
        Operation::Return,
    ] = body.program.operations.as_slice()
    {
        if let [
            Operation::ConstInt { value, .. },
            Operation::ProposeEvent { .. },
        ] = else_operations.as_slice()
        {
            Some(*value)
        } else {
            None
        }
    } else {
        None
    };
    let valid = trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(crate::TriggerStep::End)
        && trigger.spec.controller_scope == crate::TriggerControllerScope::SourceController
        && trigger.spec.subject == crate::TriggerSubject::Source
        && matches!(&trigger.spec.intervening_condition, Some(crate::TriggerConditionSpec::All(conditions))
            if conditions == &[crate::EffectCondition::ObjectDidNotAttackThisTurn])
        && trigger.spec.additional_events.is_empty()
        && trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && body.targets.is_empty()
        && body.modes.is_none()
        && amount.is_some_and(|n| {
            let mut expected = vizier_content_magic::source_control_damage_program(n);
            expected.kind = body.program.kind;
            n > 0 && body.program == expected
        });
    if !valid {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("source acquisition history"),
        ));
    }
    Ok(())
}

/// The player who put a permanent onto the battlefield serves two choices.
fn check_entry_actor(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
    body: &NodeBody,
) -> Lowered<()> {
    use crate::{TriggerCapture, TriggerEventKind};
    if trigger.captures.as_deref() == Some(&[TriggerCapture::BattlefieldEntryActor])
        && (body.event_player.is_none()
            || (vizier_content_magic::public_object_selection::decode(&body.program).is_none()
                && !(super::super::flow::payment::entry_counter_amount(&body.program).is_some()
                    && body.object_choice.as_deref()
                        == Some(&crate::compiler_land_counter_choice::resolution_object_choice())
                    && body.targets.is_empty()
                    && trigger.alternatives.is_empty()
                    && trigger.spec.additional_events.is_empty()
                    && trigger.spec.event == TriggerEventKind::ZoneChange
                    && trigger.spec.subject == crate::TriggerSubject::Any
                    && trigger.spec.from_zone.is_none()
                    && trigger.spec.to_zone == Some(crate::AbilityZone::Battlefield)
                    && trigger.spec.controller_scope == crate::TriggerControllerScope::Any
                    && !trigger.spec.exclude_source
                    && trigger.spec.observation_condition.is_none()
                    && trigger.spec.intervening_condition.is_none()
                    && matches!(
                        trigger.spec.object_filter,
                        Some(crate::TargetSpecPredicate::PermanentSubtype(_))
                    ))))
    {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Binding("entry actor choice")));
    }
    Ok(())
}

pub(super) fn bind_event_captures(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &mut NodeBody,
    // A requested player is named by role, so it takes no capture.
    requested: bool,
    // The body reads the defender of the described creature that attacked.
    attacked: bool,
) -> Lowered<()> {
    use crate::{TriggerCapture, TriggerEventKind};
    bind_stack_capture(lowering, ability, trigger, body)?;
    if body.source_acquisition_history {
        check_acquisition_history(lowering, ability, trigger, body)?;
    }
    if let Some(count) = body.turn_start_untapped_lands {
        let valid = trigger.spec.event == TriggerEventKind::StepOrPhase
            && trigger.spec.step == Some(crate::TriggerStep::Upkeep)
            && trigger.spec.controller_scope == crate::TriggerControllerScope::Any
            && trigger.spec.intervening_condition.is_none()
            && trigger.spec.observation_condition.is_none()
            && trigger.spec.additional_events.is_empty()
            && trigger.alternatives.is_empty()
            && trigger.captures.is_none()
            && body.targets.is_empty()
            && body.modes.is_none()
            && matches!((body.event_player, body.program.parameters.as_slice()),
                (Some(player), [p, n]) if *p == player && *n == count
                    && p.value_type == vizier_rules::ValueType::Player
                    && n.value_type == vizier_rules::ValueType::Int);
        if !valid {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("turn-start land snapshot"),
            ));
        }
        trigger.captures = Some(vec![TriggerCapture::ActivePlayerUntappedLandsAtTurnStart]);
    }
    bind_entry_amount(lowering, ability, trigger, body)?;
    // The inspected library uses the controller as its first player. A
    // different active player needs a separate parameter and capture.
    if body
        .program
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            vizier_rules::ActionKind::InspectLibraryTop,
        ))
        && body
            .program
            .operations
            .starts_with(&vizier_content_magic::kinship::prefix())
        && (trigger.spec.event != TriggerEventKind::StepOrPhase
            || trigger.spec.step != Some(crate::TriggerStep::Upkeep)
            || trigger.spec.controller_scope != crate::TriggerControllerScope::SourceController
            || !trigger.alternatives.is_empty()
            || !trigger.spec.additional_events.is_empty()
            || trigger.captures.is_some()
            || body.event_player.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("inspection controller upkeep"),
        ));
    }
    check_entry_actor(lowering, ability, trigger, body)?;
    // An attacker's defending player is kept beside the attacker.
    let keeps_defender = trigger.spec.event.names_attackers()
        && trigger.captures.as_deref() == Some(&[TriggerCapture::DefendingPlayer]);
    if let Some(observed) = body.observed_permanent
        && !keeps_defender
    {
        // A scheduled predecessor must remain verifiable after the parent
        // has left the stack. The recipient can check the former controller
        // and types of the same permanent, or its identity as the source.
        if body
            .program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_content_magic::SCHEDULED_PREDECESSOR_CAPTURE)
            && !(observed == event_subject::ObservedPermanent::Departure
                && trigger.alternatives.is_empty()
                && trigger.spec.event == TriggerEventKind::ZoneChange
                && trigger.spec.from_zone == Some(crate::AbilityZone::Battlefield)
                && trigger.spec.additional_events.is_empty()
                && (trigger.spec.subject == crate::TriggerSubject::Source
                    || matches!(
                        trigger.spec.subject,
                        crate::TriggerSubject::Any | crate::TriggerSubject::SourceOrMatching
                    ) && matches!(
                        trigger.spec.object_filter,
                        None | Some(crate::TargetSpecPredicate::PermanentTypes(_))
                    )))
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("the predecessor of this scheduled trigger"),
            ));
        }
        trigger.captures = Some(observed.captures());
        super::super::event_subject::describe_source(lowering, trigger)?;
    }
    // Defending-player target legality consumes the attack observation
    // even when the resolution reads only the announced creature.
    if body.targets.iter().any(|target| {
        matches!(
            target.predicate,
            crate::TargetSpecPredicate::DefendingPlayerCreature
                | crate::TargetSpecPredicate::DefendingPlayerPermanentTypes(_)
        )
    }) {
        if !matches!(
            trigger.spec.event,
            TriggerEventKind::AttackersDeclared | TriggerEventKind::AttackerUnblocked
        ) || trigger.spec.subject != crate::TriggerSubject::Source
            || !trigger.alternatives.is_empty()
            || !trigger.spec.additional_events.is_empty()
            || trigger
                .captures
                .as_ref()
                .is_some_and(|captures| *captures != [TriggerCapture::DefendingPlayer])
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("attacking source's defender"),
            ));
        }
        trigger.captures = Some(vec![TriggerCapture::DefendingPlayer]);
    }
    // A dynamic source-power payment reads the caster from payment metadata,
    // even when the consequence program does not itself read that player.
    if trigger.spec.event == TriggerEventKind::SpellCast
        && body.payment.as_ref().is_some_and(|payment| {
            payment.payer == crate::TriggerPlayer::SubjectController
                && matches!(
                    payment.cost,
                    crate::ResolutionPaymentCostSpec::DynamicGeneric(
                        crate::ResolutionNumberExpressionSpec::SourcePower
                    )
                )
        })
    {
        trigger.captures = Some(vec![TriggerCapture::SpellCaster]);
    }
    if super::event_frame::attack_group(trigger) {
        // A group keeps its player only for a body that reads it.
        if body.event_player.is_none() {
            trigger.captures = Some(Vec::new());
        }
    } else if body.event_player.is_some() && !requested {
        if super::event_frame::whole_declaration(trigger) && !attacked {
            trigger.captures = Some(vec![TriggerCapture::AttackingPlayer]);
        } else if casts_alone(&trigger.spec) {
            trigger.captures = Some(vec![TriggerCapture::SpellCaster]);
        } else if trigger.spec.event == TriggerEventKind::DrawCard {
            trigger.captures = Some(vec![TriggerCapture::DrawingPlayer]);
        } else if trigger.observes_discard_cause() {
            trigger.captures = Some(vec![TriggerCapture::DiscardCauseController]);
        } else if trigger.observes_discard() {
            trigger.captures = Some(vec![TriggerCapture::DiscardingPlayer]);
        } else if supplies_defender(trigger.spec.event) {
            trigger.captures = Some(vec![TriggerCapture::DefendingPlayer]);
        } else if trigger.spec.event == TriggerEventKind::ZoneChange && trigger.captures.is_none() {
            trigger.captures = Some(vec![TriggerCapture::BattlefieldEntryController]);
        }
    }
    // The observer of an attached creature that becomes blocked keeps the
    // creature alone, so no other value of the event reaches the body.
    if trigger.spec.event == TriggerEventKind::BecomesBlocked
        && trigger.spec.subject == crate::TriggerSubject::AttachedObject
        && trigger
            .captures
            .as_ref()
            .is_some_and(|captures| !captures.is_empty())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("defending player of an attached creature that becomes blocked"),
        ));
    }
    if let Some(payment) = body.spell_payment {
        if body.event_player.is_some()
            || event_subject::Role::of(trigger) != event_subject::Role::CastSpell
            || !body
                .program
                .parameters
                .iter()
                .filter(|p| p.value_type == vizier_rules::ValueType::Int)
                .copied()
                .eq([payment])
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("triggering spell payment"),
            ));
        }
        // The engine gives each untagged object of such a program the source,
        // so a body that reads the spell too names both values by role.
        if let Some(spell) = read_cast_spell(body) {
            use vizier_content_magic::{EventRole, tag_event_parameter};
            tag_event_parameter(&mut body.program, EventRole::Object, spell);
            tag_event_parameter(&mut body.program, EventRole::Amount, payment);
        }
        trigger.captures = Some(vec![spell_capture(lowering)]);
    }
    Ok(())
}

/// The input of the body that takes the spell of the cast, if it has one.
fn read_cast_spell(body: &NodeBody) -> Option<vizier_rules::Register> {
    body.event_spell
        .filter(|spell| body.program.parameters.contains(spell))
}

/// Lower one triggered ability with a number of the payment of its spell of
/// its own, which an ability that it holds does not share.
pub(super) fn with_spell_measure<T>(
    lowering: &mut Lowering,
    lower: impl FnOnce(&mut Lowering) -> T,
) -> T {
    let outer = lowering.spell_measure.take();
    let lowered = lower(lowering);
    lowering.spell_measure = outer;
    lowered
}

/// The capture of the number of the payment that the ability reads.
fn spell_capture(lowering: &Lowering) -> crate::TriggerCapture {
    lowering
        .spell_measure
        .unwrap_or(crate::TriggerCapture::SpellManaSpent)
}

/// An intervening "if" that reads the mana spent on the triggering spell
/// needs the trigger to keep that number. The number is then the one integer
/// of the trigger, so the body may read no other.
pub(super) fn condition_payment(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &mut NodeBody,
    condition: Option<&vizier_rules::Program>,
) -> Lowered<()> {
    let Some(condition) = condition.filter(|program| {
        program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
    }) else {
        return Ok(());
    };
    if trigger.spec.event != crate::TriggerEventKind::SpellCast {
        return Ok(());
    }
    // The engine supplies the source, the controller and the payment. A value
    // of the event, the spell or its caster, is not among them.
    let players = condition
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Player)
        .count();
    let reads_event = players != 1 || vizier_content_magic::reads_event_values(condition);
    let free = trigger.captures.as_ref().is_none_or(|captures| {
        captures.is_empty() || captures.as_slice() == [spell_capture(lowering)]
    });
    let other_number = body.program.parameters.iter().any(|parameter| {
        parameter.value_type == vizier_rules::ValueType::Int
            && body.spell_payment != Some(*parameter)
    });
    if !free || other_number || reads_event || body.modes.is_some() {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine(
                "the mana spent on a triggering spell beside another value of the event",
            ),
        ));
    }
    trigger.captures = Some(vec![spell_capture(lowering)]);
    // With that capture the engine gives each untagged object the source, so
    // the spell of the cast is named by its role.
    if let Some(spell) = read_cast_spell(body) {
        vizier_content_magic::tag_event_parameter(
            &mut body.program,
            vizier_content_magic::EventRole::Object,
            spell,
        );
        if let Some(player) = body.event_player {
            vizier_content_magic::tag_event_parameter(
                &mut body.program,
                vizier_content_magic::EventRole::Player,
                player,
            );
        }
    }
    Ok(())
}

pub(super) fn check_coin_source(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
    body: &NodeBody,
) -> Lowered<()> {
    // Random source actions receive a source object parameter. Other event
    // object captures could otherwise occupy that parameter at resolution.
    let random_source_action = body.scheduled.as_ref().is_some_and(|part| {
        if part.role != group::PartRole::RandomOutcome {
            return false;
        }
        if let NodeAbility::Spell(linked) = &part.ability {
            linked.program.operations.iter().any(|op| {
                if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = op
                {
                    then_operations.iter().chain(else_operations).any(|branch| {
                        matches!(
                            branch,
                            Operation::ApplyAction {
                                kind: vizier_rules::ActionKind::ChangeCombatMembership
                                    | vizier_rules::ActionKind::SetObjectTapped,
                                ..
                            }
                        )
                    })
                } else {
                    false
                }
            })
        } else {
            false
        }
    });
    if random_source_action
        && (trigger.spec.subject != crate::TriggerSubject::Source
            || !matches!(
                trigger.spec.event,
                crate::TriggerEventKind::AttackersDeclared
                    | crate::TriggerEventKind::BecomesBlocking
            )
            || trigger
                .captures
                .as_ref()
                .is_some_and(|captures| !captures.is_empty()))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("random combat source"),
        ));
    }
    Ok(())
}

/// The engine captures the grantor of a triggered ability only as the object
/// attacks or as a turn step begins (rule 113.7a).
pub(super) fn check_grantor(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
    body: &super::NodeBody,
) -> Lowered<()> {
    use crate::{TriggerEventKind, TriggerSubject};
    let names = vizier_content_magic::granting_object::parameter(&body.program).is_some()
        || body.modes.as_ref().is_some_and(|modes| {
            modes.modes.iter().any(|mode| {
                vizier_content_magic::granting_object::parameter(&mode.program).is_some()
            })
        });
    let captured = |spec: &crate::TriggerSpec| {
        (spec.event == TriggerEventKind::AttackersDeclared
            && spec.subject == TriggerSubject::Source)
            || spec.event == TriggerEventKind::StepOrPhase
    };
    if names && !(captured(&trigger.spec) && trigger.alternatives.iter().all(captured)) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("granting object at this event"),
        ));
    }
    Ok(())
}

pub(super) fn finish_bindings(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &Scope,
    resolution: &mut Program,
    frame: Frame,
    targets: &[crate::TargetSpec],
) -> Lowered<()> {
    if scope.untap_payment_complete {
        // This deployed trigger cursor binds controller before its target.
        let eligible = matches!(targets,
            [crate::TargetSpec { predicate: crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent,
                predicate: vizier_rules::ObjectPredicate::All(parts), ..
            }, .. }] if parts.contains(&vizier_rules::ObjectPredicate::Tapped)
                && parts.contains(&vizier_rules::ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())));
        let [target, controller, source] = resolution.parameters.as_slice() else {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("optional untap parameters"),
            ));
        };
        if !matches!(frame, Frame::Triggered { .. })
            || !eligible
            || target.value_type != vizier_rules::ValueType::Target
            || controller.value_type != vizier_rules::ValueType::Player
            || source.value_type != vizier_rules::ValueType::Object
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("optional untap parameters"),
            ));
        }
        resolution.parameters.swap(0, 1);
    }
    if let Some(count) = scope.source_counter_test
        && !source_counter_destroy(resolution, frame, targets)
    {
        count_resolving_source(resolution, count);
    } else if scope.source_counter_test.is_some() {
        // The deployed decoder reads the destroy flag from the outer block.
        let index = resolution.operations.len() - 2;
        if let Operation::If {
            then_operations, ..
        } = &mut resolution.operations[index]
        {
            let regeneration = then_operations.remove(0);
            resolution.operations.insert(index, regeneration);
        }
    }
    // The captured payment precedes the controller in the trigger's runtime
    // binding contract, independently of the order in which nodes read them.
    if scope.resolution == Resolution::Triggered
        && let Some(payment) = scope.spell_payment
        && sequence::captured_payment_discard(resolution, payment)
    {
        resolution
            .parameters
            .sort_by_key(|parameter| u8::from(*parameter != payment));
    }
    if scope.branch_decision {
        resume::validate_branch_decisions(lowering, program, resolution)?;
    }
    if scope.granting_object.is_some()
        && !((matches!(
            scope.resolution,
            Resolution::Activated | Resolution::Triggered
        ) && vizier_content_magic::granting_object::parameter(resolution).is_some())
            || (scope.resolution == Resolution::Triggered
                && vizier_content_magic::attachment_counter_token::parameters(resolution)
                    .is_some()))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("granting object program"),
        ));
    }
    // "Unattach this: It deals 1 damage. Return this": "it" is the grantor
    // (rule 201.5a), and the grammar states the object with the ability.
    if lowering.unattaches_grantor
        && scope.granting_object.is_some()
        && scope.damage_source == super::super::bindings::DamageSource::Implicit
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("the dealer after the granting permanent is unattached"),
        ));
    }
    check_event_parameters(lowering, program, scope, resolution, !targets.is_empty())
}

/// Any other consequence reads the count from the resolving source, which
/// also answers after the source left (rule 608.2h). The instruction cursor
/// commits the proposal before this read (rule 608.2c).
fn count_resolving_source(resolution: &mut Program, count: vizier_rules::Register) {
    for operation in &mut resolution.operations {
        if let Operation::Query { out, kind, inputs } = operation
            && *out == count
            && let [_, counter] = inputs.as_slice()
        {
            *kind = vizier_rules::QueryKind::ResolvingSourceCounterCount;
            *inputs = vec![*counter];
        }
    }
}

/// The cursor stages a counter proposal immediately before this live query.
/// Its supported continuation destroys the same source on a positive threshold.
fn source_counter_destroy(program: &Program, frame: Frame, targets: &[crate::TargetSpec]) -> bool {
    use vizier_rules::{ActionKind, IntegerComparison, ProposalKind, QueryKind, ValueType};
    if !matches!(
        frame,
        Frame::Triggered {
            reads_source: true,
            ..
        }
    ) || !targets.is_empty()
        || program.parameters.len() != 1
        || program.parameters[0].value_type != ValueType::Target
    {
        return false;
    }
    let [
        prefix @ ..,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: placed,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectCounterCount,
            inputs: queried,
        },
        Operation::ConstInt {
            out: threshold,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [source, counter, amount] = placed.as_slice() else {
        return false;
    };
    let [
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return false;
    };
    *source == program.parameters[0]
        && queried.as_slice() == [*source, *counter]
        && *minimum > 0
        && left == count
        && right == threshold
        && condition == holds
        && else_operations.is_empty()
        && inputs.as_slice() == [*source, *regeneration]
        && prefix
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 1 } if out == amount))
        && prefix
            .iter()
            .filter(|op| {
                matches!(
                    op,
                    Operation::ProposeEvent { .. } | Operation::ApplyAction { .. }
                )
            })
            .count()
            == 0
}

pub(super) fn supports_payment_targets(scope: &Scope, targets: &[crate::TargetSpec]) -> bool {
    if targets.is_empty() {
        return true;
    }
    if scope.target_mana_payment_complete {
        return scope.resolution == Resolution::Activated
            && scope.bindings.single_permanent_target()
            && scope.bindings.active_player_target
            && matches!(targets, [target] if target.minimum == 1 && target.maximum == 1 && target.distinct
                && matches!(target.predicate, crate::TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(_)))
            && scope.payment.as_ref().is_some_and(|payment| {
                matches!(
                    payment.cost,
                    crate::ResolutionPaymentCostSpec::DynamicGeneric(
                        crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
                    )
                ) && payment.payer == crate::TriggerPlayer::ActivePlayer
                    && payment.effect_on == crate::ResolutionPaymentOutcome::Declined
                    && payment.repetition == crate::ResolutionPaymentRepetition::Once
                    && payment.preparation_effects.is_empty()
                    && payment.alternate_effects.is_empty()
            });
    }
    if let Some(payment) = &scope.payment {
        return (scope.controller_sacrifice.is_none()
            && super::super::flow::payment_targets::admits_targets(payment))
            || super::super::flow::ownership::supports(scope, targets)
            || super::super::flow::ante_payment::supports(scope, targets)
            || super::super::card_payment::admits_targets(payment);
    }
    let Some(cost) = &scope.controller_sacrifice else {
        return true;
    };
    if scope.resolution == Resolution::Triggered
        && cost.source_only
        && cost.effect_on == crate::ResolutionSacrificeOutcome::Sacrificed
        && !targets.is_empty()
        && targets
            .iter()
            .all(|target| target.minimum == 1 && target.maximum == 1)
    {
        return true;
    }
    let [target] = targets else {
        return false;
    };
    // The stack retains the announced player. The controller's optional
    // sacrifice asks for an object only after target validation (603.3d,
    // 608.2b). On decline or unavailability there is no chosen permanent to
    // bind and the effect can still read the player from the target group.
    if scope.resolution == Resolution::Triggered
        && scope.bindings.single_player_target()
        && target.minimum == 1
        && target.maximum == 1
        && !scope.optional_resolution
        && scope.object_choice.is_none()
        && scope.number_choice.is_none()
        && cost.controller == crate::TriggerPlayer::AbilityController
        && cost.chooser == crate::ResolutionSacrificeChooser::Controller
        && cost.minimum == 0
        && !cost.source_only
        && cost.unless_opponent_counters.is_none()
        && cost.effect_on == crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
    {
        return true;
    }
    if scope.source_entry
        && scope.resolution == Resolution::Triggered
        && scope.bindings.single_player_target()
        && target.minimum == 1
        && target.maximum == 1
        && cost.controller == (crate::TriggerPlayer::TargetPlayer { target_group: 1 })
        && cost.effect_on == crate::ResolutionSacrificeOutcome::Always
        && matches!(&cost.predicate,crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(kinds) if kinds.as_slice()==[crate::PermanentType::Creature])
    {
        return true;
    }
    cost.effect_on == crate::ResolutionSacrificeOutcome::Sacrificed
        && scope.source_entry
        && scope.bindings.division.is_some()
}

#[cfg(test)]
#[path = "sacrifice_target_tests.rs"]
mod sacrifice_target_tests;

/// Event parameters must identify one object without consuming an
/// unrelated source or a different target in its place.
fn check_event_parameters(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &Scope,
    resolution: &Program,
    targeted: bool,
) -> Lowered<()> {
    // The captured source is bound by its mark, so it takes no pair value.
    if let Some(pair) = scope.pair_object
        && !resolution
            .parameters
            .iter()
            .filter(|p| p.value_type == vizier_rules::ValueType::Object)
            .copied()
            .filter(|p| Some(*p) != scope.bindings.bound_source_object())
            .eq(std::iter::once(pair).chain(scope.pair_members.into_iter().flatten()))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            // A pair trigger captures the other creature alone.
            NodeCapability::Engine("second object capture beside the combat pair"),
        ));
    }
    let source = scope.bindings.bound_source_object();
    let paid_card = || {
        if matches!(
            scope.payment.as_ref().map(|payment| &payment.cost),
            Some(crate::ResolutionPaymentCostSpec::CollectEvidence {
                exile_event_card: true,
                reflexive: None,
                ..
            })
        ) {
            !targeted
                && vizier_content_magic::ResolutionPaymentCost::valid_evidence_receipt(resolution)
        } else {
            one_captured_card(resolution, targeted, source)
        }
    };
    if scope.arrival_paid && !paid_card() {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("another bound operand beside the captured card of an event"),
        ));
    }
    let event_player = if let super::EventPlayer::Read(player)
    | super::EventPlayer::GroupDefender(Some(player))
    | super::EventPlayer::GroupAttacked(Some(player)) = scope.event_player
    {
        Some(player)
    } else {
        None
    };
    if scope.event_card.is_bound()
        && !captured_card_inputs(resolution, targeted, event_player, source)
    {
        // "Copy that creature" after its card was moved reads both.
        let gap = if scope.observed_object.is_some() {
            NodeCapability::Engine("no capture of both the departed permanent and its card")
        } else {
            NodeCapability::Engine("another bound operand beside the captured card of an event")
        };
        return Err(lowering.refuse("Program", program, gap));
    }
    Ok(())
}

/// The capture of the card that the event made supplies one object, and the
/// source of the ability is bound by its own mark beside it. Beside the
/// player of the event, which the program names by role, the controller
/// supplies the only player unless the ability also has targets.
fn captured_card_inputs(
    resolution: &Program,
    targeted: bool,
    event_player: Option<vizier_rules::Register>,
    source: Option<vizier_rules::Register>,
) -> bool {
    let count = |kind: vizier_rules::ValueType| {
        resolution
            .parameters
            .iter()
            .filter(|parameter| {
                parameter.value_type == kind
                    && Some(**parameter) != event_player
                    && Some(**parameter) != source
            })
            .count()
    };
    count(vizier_rules::ValueType::Object) == 1
        && (event_player.is_some() || count(vizier_rules::ValueType::Player) >= 1)
        && (targeted || count(vizier_rules::ValueType::Player) <= 1)
        && resolution.parameters.iter().all(|parameter| {
            matches!(
                parameter.value_type,
                vizier_rules::ValueType::Object
                    | vizier_rules::ValueType::Player
                    | vizier_rules::ValueType::Ability
                    | vizier_rules::ValueType::Definition
            ) || (targeted && parameter.value_type == vizier_rules::ValueType::Target)
        })
}

/// The trigger captures the card that its event moved and nothing else, so the
/// program takes that card and its controller.
fn one_captured_card(
    resolution: &Program,
    targeted: bool,
    source: Option<vizier_rules::Register>,
) -> bool {
    let count = |kind: vizier_rules::ValueType| {
        resolution
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == kind && Some(**parameter) != source)
            .count()
    };
    count(vizier_rules::ValueType::Object) == 1
        && count(vizier_rules::ValueType::Player) == 1
        && resolution.parameters.iter().all(|parameter| {
            matches!(
                parameter.value_type,
                vizier_rules::ValueType::Object
                    | vizier_rules::ValueType::Player
                    | vizier_rules::ValueType::Ability
                    | vizier_rules::ValueType::Definition
            )
            // The targets bind their own parameters, by announcement order.
            || targeted && parameter.value_type == vizier_rules::ValueType::Target
        })
}

pub(super) fn check_attached_attack(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
    body: &NodeBody,
    conditional: bool,
) -> Lowered<()> {
    if vizier_content_magic::attachment_counter_token::parameters(&body.program).is_some()
        && (lowering.origin != super::super::context::AbilityOrigin::Granted
            || trigger.spec
                != trigger::spec(
                    crate::TriggerEventKind::AttackersDeclared,
                    crate::TriggerSubject::Source,
                )
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || conditional
            || !body.targets.is_empty()
            || body.modes.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("granting attachment attack payload"),
        ));
    }
    // This program's object parameters are bound by the attached-attacker
    // collector, which has no mode or alternative-event payload slots.
    if vizier_content_magic::attached_counter_threshold::decode(&body.program).is_some()
        && (trigger.spec
            != trigger::spec(
                crate::TriggerEventKind::AttackersDeclared,
                crate::TriggerSubject::AttachedObject,
            )
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || conditional
            || !body.targets.is_empty()
            || body.modes.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("attached attacker payload"),
        ));
    }
    Ok(())
}

pub(super) fn bind_sacrifice(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &mut NodeBody,
    conditional: bool,
) -> Lowered<()> {
    // This continuation receives the controller and the selected object's
    // pre-move snapshot only for the ordinary controller-upkeep trigger.
    if body.sacrifice_subtype_used {
        let expected = crate::ability_spec::step_trigger_spec(
            crate::TriggerStep::Upkeep,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
        );
        if trigger.spec != expected
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || conditional
            || !body.targets.is_empty()
            || body.modes.is_some()
            || body.payment.is_some()
            || body.object_choice.is_some()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("sacrifice subtype trigger inputs"),
            ));
        }
    }
    if let Some(sacrifice) = body.controller_sacrifice.take() {
        if (sacrifice.unless_opponent_counters.is_some()
            && (trigger.spec.event != crate::TriggerEventKind::ZoneChange
                || trigger.spec.subject != crate::TriggerSubject::Source
                || trigger.spec.from_zone.is_some()
                || trigger.spec.to_zone != Some(crate::AbilityZone::Battlefield)
                || trigger.spec.observation_condition.is_some()
                || trigger.spec.intervening_condition.is_some()
                || !trigger.spec.additional_events.is_empty()
                || trigger.captures.is_some()
                || conditional))
            || !trigger.alternatives.is_empty()
            || trigger.spec.resolution_sacrifice.is_some()
            || (trigger.spec.subject == crate::TriggerSubject::AttachedObject
                && !attached_sacrifice_of_another(&trigger.spec, &sacrifice)
                && !(body.observed_permanent == Some(event_subject::ObservedPermanent::StepHost)
                    && sacrifice.controller == crate::TriggerPlayer::ActivePlayer
                    && !sacrifice.source_only
                    && !sacrifice.exclude_source
                    && sacrifice.minimum == 0
                    && (sacrifice.predicate == crate::TargetSpecPredicate::Permanent
                        || matches!(&sacrifice.predicate,
                            crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(types)
                            if types.len() == 1))
                    && sacrifice.effect_on
                        == crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable
                    && !conditional
                    && body.targets.is_empty()
                    && body.modes.is_none()
                    && body.program.captures.is_empty()
                    && matches!(body.program.parameters.as_slice(), [player, host]
                        if Some(*player) == body.event_player
                            && host.value_type == vizier_rules::ValueType::Object)))
            || !trigger.bind_sacrifice_actor(sacrifice.controller)
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("resolution sacrifice in this trigger"),
            ));
        }
        trigger.bind_controller_sacrifice(*sacrifice);
    }
    Ok(())
}

/// The sacrifices beside an attached permanent that name no host: the source
/// itself ("you may sacrifice this Equipment") and the choice of the player
/// who controlled a departed host (rules 608.2h and 701.21a).
fn attached_sacrifice_of_another(
    spec: &crate::TriggerSpec,
    sacrifice: &crate::ResolutionSacrificeSpec,
) -> bool {
    sacrifice.source_only && sacrifice.controller == crate::TriggerPlayer::AbilityController
        || sacrifice.controller == crate::TriggerPlayer::SubjectController
            && spec.event == crate::TriggerEventKind::ZoneChange
}

pub(super) fn optional_graveyard_return(
    lowering: &mut Lowering,
    program: &ir::Program,
    targets: Vec<crate::TargetSpec>,
) -> Lowered<NodeBody> {
    if !matches!(targets.as_slice(), [target]
            if target.minimum == 1 && target.maximum == 1
                && matches!(&target.predicate, crate::TargetSpecPredicate::SourceControllerZoneCards {
                    zone: crate::AbilityZone::Graveyard, card_types
                } if card_types == &[crate::PermanentType::Creature]))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("optional target move contract"),
        ));
    }
    let mut resolution =
        crate::compiler_effects::optional_target_move::lower(crate::ZoneMoveDestination::OwnerHand)
            .expect("owner hand has an optional move program");
    // Combat observation supplies the damaged player. The choice and
    // move belong to the Aura's controller, a distinct player binding.
    let controller = resolution.parameters[1];
    resolution.captures.push(vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::ControllerAtCreation,
        value_type: vizier_rules::ValueType::Player,
    });
    resolution.operations.insert(
        0,
        Operation::Capture {
            capture_tag: 0,
            value: controller,
        },
    );
    Ok(NodeBody {
        targets,
        ..NodeBody::from_program(resolution)
    })
}

pub(super) fn check_resolution_inputs(
    lowering: &mut Lowering,
    frame: Frame,
    scope: &mut Scope,
    targets: &[crate::TargetSpec],
    program: &ir::Program,
) -> Lowered<Vec<crate::ManaColor>> {
    let mana_kinds = scope.mana_choice.take().unwrap_or_default();
    // The controller picks the kind as the ability is activated, so only an
    // activated mana ability takes the choice, and the choice covers
    // exactly one production (rule 605.1a).
    // A restriction belongs to the whole ability, so it too covers exactly
    // one production (rule 106.6).
    if (!mana_kinds.is_empty() && !matches!(frame, Frame::Activated { .. }))
        || ((!mana_kinds.is_empty() || scope.mana_restriction.is_some())
            && scope.mana_productions != 1)
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("mana choice outside a mana ability"),
        ));
    }
    if !supports_payment_targets(scope, targets) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("a payment during resolution beside these targets"),
        ));
    }
    if scope
        .compound_search
        .as_ref()
        .is_some_and(|binding| binding.step != super::super::bindings::SearchStep::Complete)
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished library search"),
        ));
    }
    if scope
        .search_single
        .as_ref()
        .is_some_and(|binding| binding.step != super::super::bindings::SearchStep::Complete)
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("unfinished library search"),
        ));
    }
    Ok(mana_kinds)
}

pub(super) fn bind_untap_restriction(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &mut Scope,
    targets: &[crate::TargetSpec],
    resolution: &mut Program,
) -> Lowered<()> {
    if scope.source_untap == Some(super::super::bindings::SourceUntapFact::Tapped) {
        if !targets.is_empty()
            || scope.continuous.len() != 1
            || scope.keywords != [crate::GrantedKeyword::Shroud]
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Slot("source untap operands"),
            ));
        }
        let capture = vizier_rules::CaptureSpec {
            tag: vizier_content_magic::UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: vizier_rules::ValueType::Object,
        };
        scope.continuous = vec![
            crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                crate::GrantedKeyword::Shroud,
                capture,
            ),
        ];
        *resolution = crate::compiler_untap_step::source_shroud_tap_program();
    } else if scope.source_untap == Some(super::super::bindings::SourceUntapFact::Skip) {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("source untap completion"),
        ));
    }
    Ok(())
}

pub(super) fn check_trigger_payment(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    frame: Frame,
    trigger: &trigger::NodeTrigger,
    body: &NodeBody,
    conditional: bool,
) -> Lowered<()> {
    if event_subject::Role::of(trigger) == event_subject::Role::AttachedTapped
        && body
            .payment
            .as_ref()
            .is_some_and(|payment| payment.payer == crate::TriggerPlayer::SubjectController)
        && !(trigger.alternatives.is_empty()
            && trigger.spec.additional_events.is_empty()
            && !conditional
            && body.targets.is_empty()
            && body.modes.is_none()
            && body.program.captures.is_empty()
            && matches!(body.program.parameters.as_slice(), [host]
                if host.value_type == vizier_rules::ValueType::Object))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("attached payment object"),
        ));
    }
    if body.payment.as_deref().is_some_and(|payment| {
        !body.targets.is_empty()
            && !super::super::card_payment::admits_targets(payment)
            && !super::super::flow::payment_targets::admits_targets(payment)
    }) {
        let gap = NodeCapability::Engine("a payment during resolution beside these targets");
        return Err(lowering.refuse(TYPE, ability, gap));
    }
    if matches!(
        body.payment.as_ref().map(|payment| &payment.cost),
        Some(crate::ResolutionPaymentCostSpec::PerSelectedPermanent { .. })
    ) && !(trigger.alternatives.is_empty()
        && trigger.spec.additional_events.is_empty()
        && trigger.spec.event == crate::TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(crate::TriggerStep::Upkeep)
        && trigger.spec.controller_scope == crate::TriggerControllerScope::Any
        && matches!(
            frame,
            Frame::Triggered {
                event_player: super::EventPlayer::TurnPlayer,
                ..
            }
        ))
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Binding("upkeep payment turn player"),
        ));
    }
    // The land-play observer takes no payment or sacrifice. Without the
    // marker it observes the later plays, which the condition must name.
    let observes_later_plays_only = std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .filter(|spec| spec.event == crate::TriggerEventKind::LandPlayed)
        .map(|spec| {
            !spec
                .observation_condition
                .as_ref()
                .is_some_and(crate::TriggerObservationCondition::marks_card_play)
        })
        .reduce(|left, right| left || right);
    if let Some(later_only) = observes_later_plays_only
        && ((later_only && !conditional)
            || body.payment.is_some()
            || body.controller_sacrifice.is_some())
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("later land play without payment"),
        ));
    }
    Ok(())
}

pub(super) fn entry_damage(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &NodeBody,
    guarded: bool,
) -> Lowered<()> {
    if vizier_content_magic::attached_entry_power_damage_program::is_program(&body.program) {
        if trigger.spec.event != crate::TriggerEventKind::ZoneChange
            || trigger.spec.subject != crate::TriggerSubject::Source
            || trigger.spec.from_zone.is_some()
            || trigger.spec.to_zone != Some(crate::AbilityZone::Battlefield)
            || trigger.spec.observation_condition.is_some()
            || trigger.spec.intervening_condition.is_some()
            || !trigger.spec.additional_events.is_empty()
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || guarded
            || !body.targets.is_empty()
            || body.modes.is_some()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("record of the attachment as the source entered"),
            ));
        }
        trigger.spec.controller_scope = crate::TriggerControllerScope::SourceController;
    }
    Ok(())
}

/// The zone of the card that the trigger's event made, when the trigger can
/// capture that card. `card_readable` says that no condition reads the
/// captured value as the object before the event.
pub(super) fn event_successor_zone(
    trigger: &trigger::NodeTrigger,
    card_readable: bool,
    announcement: &ir::Announcement,
) -> Option<crate::AbilityZone> {
    use crate::{AbilityZone, TriggerEventKind};
    let spec = &trigger.spec;
    if !card_readable || trigger.captures.is_some() || announcement.modes.is_some() {
        return None;
    }
    // A discard names no destination: the card goes to a graveyard unless
    // an effect or madness sends it elsewhere (rules 701.9a and 702.35a).
    // Each read tests that the card is in that graveyard.
    if trigger.observes_discard() {
        return Some(AbilityZone::Graveyard);
    }
    // A sacrifice names no destination either: the permanent goes to a
    // graveyard unless an effect sends it elsewhere (rule 701.21a).
    let destination = |other: &crate::TriggerSpec| {
        if other.event != TriggerEventKind::ZoneChange || !other.additional_events.is_empty() {
            None
        } else if other.zone_change_reason == crate::ZoneChangeReasonFilter::Sacrifice {
            Some(AbilityZone::Graveyard)
        } else {
            other
                .to_zone
                .filter(|zone| matches!(zone, AbilityZone::Graveyard | AbilityZone::Exile))
        }
    };
    // Every alternative moves a card to a graveyard or to exile, and the
    // card of the one that happened is captured, whatever its subject. Each
    // read then tests its own zone.
    trigger
        .alternatives
        .iter()
        .all(|other| destination(other).is_some())
        .then(|| destination(spec))
        .flatten()
}

pub(super) fn trigger_inputs(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    frame: Frame,
    trigger: &mut trigger::NodeTrigger,
    body: &mut NodeBody,
    guarded: bool,
) -> Lowered<()> {
    let ir::Ability::Triggered {
        announcement,
        limits,
        intervening_if,
        ..
    } = ability
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Lowering));
    };
    bind_artifact_upkeep(
        lowering,
        ability,
        trigger,
        body,
        guarded || intervening_if.is_some() || limits.total.is_some() || limits.per_turn.is_some(),
    )?;

    let modal = announcement.modes.is_some();
    let intervening = intervening_if.is_some();
    // The stored-number action consumes the upkeep controller and the
    // original source, with the decline owned by the action itself.
    if vizier_content_magic::decode_object_stored_integer(&body.program)
        .is_ok_and(|choice| choice.is_some())
    {
        let expected = crate::ability_spec::step_trigger_spec(
            crate::TriggerStep::Upkeep,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
        );
        if trigger.spec != expected
            || !trigger.reads_source
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || guarded
            || modal
            || intervening
            || !body.targets.is_empty()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("stored number upkeep inputs"),
            ));
        }
    }
    // The predecessor collector supplies the observed object and ability to
    // this deployed optional-target program in that order.
    if frame == Frame::ObservedDeparture
        && (body.program
            != vizier_content_magic::duplicate_departed_counters_target_group_program()
            || body.modes.is_some()
            || !matches!(body.targets.as_slice(), [target] if target.minimum == 0 && target.maximum == 1))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("observed departure inputs"),
        ));
    }
    if source_counter_removal_program(&body.program) {
        let expected = crate::ability_spec::step_trigger_spec(
            crate::TriggerStep::Upkeep,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
        );
        if trigger.spec != expected
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || guarded
            || modal
            || intervening
            || !body.targets.is_empty()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("source counter upkeep inputs"),
            ));
        }
    }
    // This deployed program takes the source and its attached object in the
    // upkeep collector's two object slots. Validate the complete frame before
    // assigning that collector; the body operands were checked independently.
    if body.uses_attached_object && attached_counter_power_program(&body.program) {
        let expected = crate::ability_spec::step_trigger_spec(
            crate::TriggerStep::Upkeep,
            crate::TriggerControllerScope::SourceController,
            crate::SourceTapCondition::Any,
        );
        if trigger.spec != expected
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || guarded
            || modal
            || intervening
            || !body.targets.is_empty()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("attached counter upkeep inputs"),
            ));
        }
        trigger.spec.subject = crate::TriggerSubject::AttachedObject;
    }
    if matches!(
        trigger.spec.subject,
        crate::TriggerSubject::AttacksAttachedPlayer
            | crate::TriggerSubject::PlayerAttacksSourceController
    ) {
        let mut expected = if trigger.spec.subject == crate::TriggerSubject::AttacksAttachedPlayer {
            vizier_content_magic::attached_player_trigger_programs::attached_player_life_draw_gain_program()
        } else {
            vizier_content_magic::attached_player_trigger_programs::optional_attach_to_attacking_player_program()
        };
        expected.kind = body.program.kind;
        if guarded
            || modal
            || intervening
            || limits.total.is_some()
            || limits.per_turn.is_some()
            || !trigger.alternatives.is_empty()
            || !body.targets.is_empty()
            || body.program != expected
            || lowering.enchanted_controller.is_none()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("player Aura combat inputs"),
            ));
        }
        trigger.captures = Some(vec![if trigger.spec.subject
            == crate::TriggerSubject::AttacksAttachedPlayer
        {
            crate::TriggerCapture::DefendingPlayer
        } else {
            crate::TriggerCapture::AttackingPlayer
        }]);
        body.uses_attached_object = true;
    }
    bind_event_subject(lowering, ability, trigger, body, guarded, modal)?;
    if trigger.spec.subject == crate::TriggerSubject::AttachedObject && body.activated_stack_read {
        body.uses_attached_object = true;
    }
    body.uses_attached_object |= trigger::observes_attached_step(trigger)
        || trigger.spec.subject == crate::TriggerSubject::AttacksAttachedOrSourcePlayer;
    check_attached_attack(lowering, ability, trigger, body, guarded)?;
    check_trigger_payment(lowering, ability, frame, trigger, body, intervening)?;
    if trigger.spec.subject == crate::TriggerSubject::ControlledCreatureTokensCombatDamage {
        // The collector supplies the damaged player and total for target
        // legality. Resolution must use a procedure that consumes those
        // facts through the deployed target or controller capture contract.
        if body.targets.is_empty() {
            super::bind_controller(lowering, body)?;
        }
        let mut draw = vizier_content_magic::convert_program::token_damage_draw();
        draw.kind = body.program.kind;
        // The target predicate reads the damaged player and the total, so a
        // program with that one target consumes both. A program without a
        // target has only the deployed draw.
        let supported = (body.targets.is_empty() && body.program == draw)
            || matches!(body.targets.as_slice(), [target]
                if target.minimum == 1 && target.maximum == 1
                    && target.predicate == crate::TargetSpecPredicate::CapturedCombatDamageGraveyardSpell);
        if guarded
            || modal
            || intervening
            || limits.total.is_some()
            || limits.per_turn.is_some()
            || !supported
            || body.optional_resolution
            || body.scheduled.is_some()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("grouped combat damage resolution"),
            ));
        }
    }
    check_damage_watch(lowering, ability, trigger)?;
    trigger.take_unread_total(body);
    trigger.check_damage_inputs(lowering, ability, body)?;
    body.uses_attached_object |= observes_host_damage(trigger, &body.program);
    let requested = matches!(
        frame,
        Frame::Triggered {
            event_player: super::EventPlayer::Requested,
            ..
        }
    ) || name_copied_cast_by_role(trigger, body);
    // The defending player that an attack on described defenders keeps must
    // not take the place of "you".
    if body.event_player.is_none()
        && trigger.spec.event.names_attackers()
        && (trigger.spec.subject == crate::TriggerSubject::Source
            || crate::oracle_node::group_trigger::is_described(&trigger.spec))
        && trigger.captures.as_deref() == Some(&[crate::TriggerCapture::DefendingPlayer])
    {
        super::bind_controller(lowering, body)?;
    }
    let attacked = matches!(
        frame,
        Frame::Triggered {
            event_player: super::EventPlayer::Defender(_),
            ..
        }
    );
    crate::oracle_node::event_stack_object::bind(trigger, body);
    bind_event_captures(lowering, ability, trigger, body, requested, attacked)?;
    // A later binding must not replace the capture of the card.
    if body.event_successor_read
        && trigger.captures.as_deref() != Some(&[crate::TriggerCapture::ZoneChangeSuccessor])
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("another bound operand beside the captured card of an event"),
        ));
    }
    check_coin_source(lowering, ability, trigger, body)?;
    // The abilities of the alternatives share one schedule, which can read an
    // input of the event only where every alternative supplies it. The card
    // that the event moved is one that each supplies. With no capture, none
    // reads any.
    if body.scheduled.is_some()
        && !trigger.alternatives.is_empty()
        && ((trigger.captures.is_some() && !body.event_successor_read)
            || body.event_player.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("delayed schedule for one of several events"),
        ));
    }
    Ok(())
}

/// A copy of the observed spell reads the spell itself (rule 707.10), and
/// the caster capture keeps no spell. A body that reads both the spell and
/// "that player" names each of the two by role.
fn name_copied_cast_by_role(trigger: &trigger::NodeTrigger, body: &mut NodeBody) -> bool {
    use vizier_content_magic::{EventRole, tag_event_parameter};
    use vizier_rules::{ActionKind, ValueType};
    let Some(player) = body.event_player else {
        return false;
    };
    if trigger.spec.event != crate::TriggerEventKind::SpellCast
        || trigger.captures.is_some()
        || body.payment.is_some()
        || body.modes.is_some()
    {
        return false;
    }
    let copies = vizier_rules::inspect_invocations(&body.program)
        .actions
        .iter()
        .any(|site| {
            matches!(
                site.kind,
                ActionKind::CopyStackObject | ActionKind::CopyStackObjectForEach
            )
        });
    let mut objects = body
        .program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object);
    let (Some(spell), None) = (objects.next().copied(), objects.next()) else {
        return false;
    };
    if copies {
        tag_event_parameter(&mut body.program, EventRole::Object, spell);
        tag_event_parameter(&mut body.program, EventRole::Player, player);
    }
    copies
}

/// Two watches of one ability could both see one damage, and the ability
/// would trigger twice (rule 603.2c), so their recipients or the kinds of
/// their sources must differ.
fn check_damage_watch(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
) -> Lowered<()> {
    let (mut watches, mut players, mut permanents, mut extended) = (0, 0, 0, false);
    let mut dealers = Vec::new();
    for spec in std::iter::once(&trigger.spec).chain(&trigger.alternatives) {
        extended |= !spec.additional_events.is_empty();
        if let crate::TriggerSubject::MatchingDamage(watch) = spec.subject {
            watches += 1;
            players += usize::from(watch.players != vizier_content_magic::DamagedPlayers::Excluded);
            permanents += usize::from(watch.permanents);
            dealers.push(watch.dealer);
        }
    }
    // A permanent and a spell are never the same source of one damage.
    let apart = watches == 2
        && dealers.contains(&vizier_content_magic::DamageDealer::Permanent)
        && dealers.contains(&vizier_content_magic::DamageDealer::Spell);
    let players_shared = players > 1 && !super::super::held_dealer::disjoint_dealers(ability);
    if watches > 0 && (extended || !apart && (players_shared || permanents > 1)) {
        return Err(lowering.refuse(TYPE, ability, damage_watch_gap()));
    }
    Ok(())
}

/// The damage observation keeps no value of its event for an intervening "if"
/// (rule 603.4). The condition is about the watcher, or its program names
/// nothing of the event.
pub(super) fn check_damage_watch_condition(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &trigger::NodeTrigger,
    condition: Option<&vizier_rules::Program>,
) -> Lowered<()> {
    let printed = matches!(
        ability,
        ir::Ability::Triggered { intervening_if: Some(condition), .. }
            if !matches!(
                condition,
                ir::Condition::ObjectMatches {
                    object: ir::ObjectRef::Source,
                    ..
                }
            )
    );
    let watches = std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .any(|spec| matches!(spec.subject, crate::TriggerSubject::MatchingDamage(_)));
    // "If that creature was dealt excess damage" asks about the damaged
    // permanent, which each observation of such a watch keeps.
    if let Some(kept) = super::super::excess_history::asks_damaged(ability, trigger) {
        return if kept && condition.is_some() {
            Ok(())
        } else {
            Err(lowering.refuse(TYPE, ability, damage_watch_gap()))
        };
    }
    // The observer itself compares the amount with a number or a toughness.
    let observed = trigger.alternatives.is_empty()
        && matches!(
            trigger.spec.observation_condition,
            Some(
                crate::TriggerObservationCondition::RecipientDamageEquals(_)
                    | crate::TriggerObservationCondition::DamageEqualsToughness(_)
            )
        );
    if printed
        && watches
        && !observed
        && !condition.is_some_and(|program| {
            program.captures.is_empty() || asks_damaged_player(trigger, program)
        })
    {
        return Err(lowering.refuse(TYPE, ability, damage_watch_gap()));
    }
    Ok(())
}

/// "If that player ...": each observation of every watch of the trigger keeps
/// the one damaged player, and the condition names nothing else of the event.
fn asks_damaged_player(trigger: &trigger::NodeTrigger, condition: &vizier_rules::Program) -> bool {
    vizier_content_magic::reads_event_player_only(condition)
        && std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| {
                matches!(spec.subject, crate::TriggerSubject::MatchingDamage(watch)
                    if watch.stores_player() && !watch.names_dealer_controller())
            })
}

fn damage_watch_gap() -> NodeCapability {
    NodeCapability::Engine("damage watch with a condition, two events or two recipient kinds")
}

fn attached_counter_power_program(program: &Program) -> bool {
    let Some(value) = program.operations.iter().find_map(|op| {
        if let Operation::ConstInt { out, value } = op {
            (out.index == 5).then_some(*value)
        } else {
            None
        }
    }) else {
        return false;
    };
    let Ok(threshold) = u32::try_from(value) else {
        return false;
    };
    threshold > 0
        && *program
            == vizier_content_magic::attached_counter_power_damage_destroy_program(
                crate::CounterKind::PlusOnePlusZero,
                1,
                threshold,
            )
}

fn source_counter_removal_program(program: &Program) -> bool {
    let Some(Operation::ConstInt { value, .. }) = program.operations.first() else {
        return false;
    };
    let Some(counter) = crate::CounterKind::from_runtime_tag(*value) else {
        return false;
    };
    *program == crate::compiler_source_counters::counter_removal_then_sacrifice_program(counter)
}

pub(super) fn check_opponent_choices(
    lowering: &mut Lowering,
    scope: &Scope,
    frame: Frame,
    modal: bool,
    targets: &[crate::TargetSpec],
    program: &ir::Program,
) -> Lowered<()> {
    // The one program that deals damage between the chosen targets of two
    // players holds those two groups and nothing else.
    if scope.opponent_target_damage
        && !(scope.emitter.is_sole_program()
            && matches!(frame, Frame::Activated { .. })
            && !modal
            && matches!(targets, [first, second]
                if first.minimum == 1 && first.maximum == 1
                    && second.minimum == 1 && second.maximum == 1
                    && first.predicate == crate::TargetSpecPredicate::Any
                    && second.predicate == crate::TargetSpecPredicate::Any
                    && first.chooser == crate::TargetChooser::AbilityController
                    && second.chooser == crate::TargetChooser::OpponentChosenByAbilityController))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("damage targets that an opponent chooses in this form"),
        ));
    }
    if scope.opponent_sacrifice_pending {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("opponent sacrifice continuation"),
        ));
    }
    Ok(())
}

pub(super) fn unbound_trigger() -> Frame {
    use super::EventPlayer;
    Frame::Triggered {
        reads_source: false,
        identity_source: false,
        step_event: false,
        beginning_combat: false,
        attack_declaration: false,
        controlled_attack_declaration: false,
        attached_departure: false,
        attached_graveyard_event: false,
        event_successor_zone: None,
        graveyard_arrival: false,
        subject_role: super::super::event_subject::Role::None,
        source_entry: false,
        source_subject: false,
        source_dealer: false,
        damage_amount: super::super::bindings::EventAmount::Unavailable,
        clash_outcome: false,
        finished_vote: false,
        observes_object: false,
        attached_tap_source: false,
        pair: None,
        discarded_card: None,
        observed_permanent: None,
        event_player: EventPlayer::Unavailable,
        schedule_parent: super::super::delayed::general::Parent::Unproved,
    }
}

pub(super) fn attached_creature_departure(
    host: Option<super::super::context::Host>,
    trigger: &trigger::NodeTrigger,
    announcement: &ir::Announcement,
) -> bool {
    use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
    let mut expected = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::AttachedObject);
    expected.from_zone = Some(AbilityZone::Battlefield);
    expected.object_filter = Some(crate::TargetSpecPredicate::PermanentTypes(vec![
        crate::PermanentType::Creature,
    ]));
    host == Some(super::super::context::Host::Typed(
        crate::PermanentType::Creature,
    )) && trigger.spec == expected
        && trigger.captures.is_none()
        && announcement.targets.is_empty()
        && announcement.modes.is_none()
}

pub(super) fn binds_host_departure(frame: Frame) -> bool {
    matches!(
        frame,
        Frame::Triggered {
            attached_departure: true,
            ..
        }
    )
}

/// Whether the observer can store the activated ability for a copy: your own
/// activations, or those of the permanent that the source is attached to,
/// whoever controls it.
fn observes_a_copied_ability(trigger: &trigger::NodeTrigger) -> bool {
    trigger.spec.controller_scope == crate::TriggerControllerScope::SourceController
        || trigger.spec.subject == crate::TriggerSubject::AttachedObject
}

fn captures_activated_ability(trigger: &trigger::NodeTrigger, body: &NodeBody) -> bool {
    body.activated_stack_read
        && matches!(
            trigger.spec.activation_kind_filter,
            crate::TriggerActivationKindFilter::NonMana
                | crate::TriggerActivationKindFilter::Loyalty
        )
        && matches!(
            trigger.spec.subject,
            crate::TriggerSubject::Any | crate::TriggerSubject::AttachedObject
        )
        && trigger.spec.additional_events.is_empty()
        && trigger.spec.observation_condition.is_none()
        && trigger.spec.intervening_condition.is_none()
        && trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && body.targets.is_empty()
        && body.modes.is_none()
        && !body.optional_resolution
        && {
            let mut expected = crate::compiler_copy_activation::program();
            expected.kind = body.program.kind;
            body.program == expected
        }
        && body.program.parameters.iter().map(|p| p.value_type).eq([
            vizier_rules::ValueType::Player,
            vizier_rules::ValueType::Object,
        ])
}

pub(super) fn finish_unpaid_control(
    lowering: &mut Lowering,
    frame: Frame,
    program: &ir::Program,
    scope: &mut Scope,
    targets: &[crate::TargetSpec],
    resolution: &mut Program,
) -> Lowered<()> {
    if scope.unpaid_opponent_control {
        if !matches!(
            frame,
            Frame::Triggered {
                step_event: true,
                ..
            }
        ) || !targets.is_empty()
            || scope.payment.is_none()
            || !scope.continuous.is_empty()
        {
            return Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Binding("opponent control continuation"),
            ));
        }
        *resolution = vizier_content_magic::upkeep_opponent_control_program::program();
        scope.continuous.push(
            crate::compiler_continuous_effect::captured_controller_contribution(
                crate::compiler_continuous_captures::target_controller_effect_captures(),
            ),
        );
    }
    Ok(())
}

pub(super) fn source_protection(
    lowering: &mut Lowering,
    frame: Frame,
    program: &ir::Program,
    targets: Vec<crate::TargetSpec>,
) -> Lowered<NodeBody> {
    if !matches!(
        frame,
        Frame::Activated {
            variable_x: false,
            cost_object: false,
            payment_input: None,
            ..
        }
    ) || program.instructions.len() != 1
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Slot("source chosen color protection frame"),
        ));
    }
    Ok(NodeBody {
        targets,
        continuous: vec![vizier_content_magic::chosen_color_protection::contribution()],
        ..NodeBody::from_program(vizier_content_magic::chosen_color_protection::resolution())
    })
}

pub(super) fn bind_artifact_upkeep(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &NodeBody,
    additional: bool,
) -> Lowered<()> {
    // The deployed copy program obtains its attachment from this exact step
    // subscription. Other events and intervening conditions have different
    // capture and recheck contracts.
    if vizier_content_magic::artifact_name_group_program::minimum(&body.program).is_some() {
        if trigger.spec.event != crate::TriggerEventKind::StepOrPhase
            || trigger.spec.step != Some(crate::TriggerStep::Upkeep)
            || trigger.spec.controller_scope != crate::TriggerControllerScope::SourceController
            || trigger.spec.subject != crate::TriggerSubject::Any
            || trigger.spec.intervening_condition.is_some()
            || trigger.spec.observation_condition.is_some()
            || !trigger.spec.additional_events.is_empty()
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || additional
            || !body.targets.is_empty()
            || body.modes.is_some()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("attached copy step"),
            ));
        }
        trigger.spec.subject = crate::TriggerSubject::AttachedObject;
    }
    Ok(())
}

pub(super) fn capture_resolution_source(
    lowering: &mut Lowering,
    frame: Frame,
    scope: &mut Scope,
    program: &ir::Program,
) -> Lowered<()> {
    if scope.bindings.source == super::super::bindings::SourceBinding::IdentityOnly {
        if let Some(source) = scope.bindings.bound_source_object() {
            if !scope
                .emitter
                .capture_available(super::super::emit::EXPLICIT_SOURCE.tag)
            {
                return Err(lowering.refuse(
                    "Program",
                    program,
                    NodeCapability::Binding("source identity capture collision"),
                ));
            }
            scope.emitter.capture_source(source);
        }
        return Ok(());
    }
    // An optional cost of a spell leaves its object with the announced
    // choices, where an unmarked source would take it (rule 113.7a).
    if frame == Frame::Spell
        && lowering.optional_object_cost
        && lowering.casting_input.is_none()
        && scope
            .emitter
            .capture_available(super::super::emit::EXPLICIT_SOURCE.tag)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    // Unmarked object parameters consume objects chosen for costs or
    // observed by the trigger. A source read must retain the ability's
    // own source, including last known information (113.7a and 608.2h).
    // A trigger that stores the event's player on a read stores no object.
    // The card that the event moved takes the stored object, so the source
    // beside it needs its own mark (rule 603.10a).
    let beside_card = (scope.event_card.is_bound() || scope.arrival_paid)
        && scope
            .emitter
            .capture_available(super::super::emit::EXPLICIT_SOURCE.tag);
    let stores_player = matches!(
        frame,
        Frame::Triggered {
            event_player: super::EventPlayer::CaptureOnRead | super::EventPlayer::SpellCaster(_),
            ..
        }
    ) && matches!(scope.event_player, super::EventPlayer::Read(_));
    // A combat pair stores the other creature, which must not take the
    // place of the source.
    let observes_pair = scope.pair_object.is_some();
    if stores_player && !observes_pair {
        return Ok(());
    }
    if (observes_pair
        || beside_card
        || matches!(
            frame,
            Frame::Activated {
                cost_object: true,
                ..
            } | Frame::Triggered {
                observes_object: true,
                ..
            }
        ))
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    Ok(())
}

fn bind_stack_capture(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &NodeBody,
) -> Lowered<()> {
    use crate::{TriggerCapture, TriggerEventKind};
    // Your own observed activation names its stack object only when the body
    // reads it. A mana ability never uses the stack (rule 605.3b).
    if trigger.spec.event == TriggerEventKind::AbilityActivated
        && body.activated_stack_read
        && trigger.spec.activation_kind_filter != crate::TriggerActivationKindFilter::Mana
        && observes_a_copied_ability(trigger)
        && body.program
            != vizier_content_magic::attached_trigger_programs::counter_activated_ability()
    {
        if !captures_activated_ability(trigger, body) {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("activated stack ability"),
            ));
        }
        trigger.captures = Some(vec![TriggerCapture::ActivatedStackAbility]);
    }
    if trigger.spec.event == TriggerEventKind::AbilityActivated
        && trigger.spec.subject == crate::TriggerSubject::AttachedObject
        && body.activated_stack_read
        && trigger.captures.is_none()
    {
        if trigger.spec.controller_scope != crate::TriggerControllerScope::Any
            || trigger.spec.activation_cost_filter != crate::TriggerActivationCostFilter::TapsSource
            || trigger.spec.activation_kind_filter != crate::TriggerActivationKindFilter::NonMana
            || !trigger.alternatives.is_empty()
            || !trigger.spec.additional_events.is_empty()
            || trigger.captures.is_some()
            || trigger.spec.object_filter.is_some()
            || trigger.spec.observation_condition.is_some()
            || trigger.spec.intervening_condition.is_some()
            || !body.targets.is_empty()
            || body.modes.is_some()
            || body.program
                != vizier_content_magic::attached_trigger_programs::counter_activated_ability()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("attached activated stack ability"),
            ));
        }
        trigger.captures = Some(vec![TriggerCapture::ActivatedStackAbility]);
    }
    // The observer stores the spell or ability in place of the permanent, so
    // the body can read no other object of the event.
    if body.targeting_stack_read {
        let objects = body
            .program
            .parameters
            .iter()
            .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Object)
            .count();
        let players = std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| {
                spec.event == TriggerEventKind::BecomesTarget && spec.additional_events.is_empty()
            })
            && std::iter::once(&trigger.spec)
                .chain(&trigger.alternatives)
                .any(|spec| spec.subject == crate::TriggerSubject::TargetedPlayer);
        if trigger.spec.event != TriggerEventKind::BecomesTarget
            || !trigger.alternatives.is_empty() && !players
            || !trigger.spec.additional_events.is_empty()
            || trigger.captures.is_some()
            || objects != 1
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("stack object of a targeting event"),
            ));
        }
        trigger.captures = Some(vec![TriggerCapture::ActivatedStackAbility]);
    }
    Ok(())
}

/// A trigger for one change of the counters on one permanent, whose observer
/// stores how many counters changed (rule 603.2c). "A counter" triggers once
/// for each counter, and a group of permanents has no one count.
fn counts_a_counter_change(spec: &crate::TriggerSpec) -> bool {
    matches!(
        spec.event,
        crate::TriggerEventKind::CountersPlaced(_)
            | crate::TriggerEventKind::AnyCountersPlaced
            | crate::TriggerEventKind::CountersRemoved(_)
    ) && spec.subject != crate::TriggerSubject::SimultaneousMatching
        && spec.additional_events.is_empty()
}

/// Store the amount of an event whose trigger has an event condition. The
/// observer of a life change or of a player's act keeps the amount beside the
/// condition that it tests. A condition of a life change may read no value of
/// it; an act keeps its number for the condition and the body alike.
pub(super) fn amount_beside_condition(
    trigger: &trigger::NodeTrigger,
    reads_no_value: bool,
    announcement: &ir::Announcement,
    amount: &mut super::super::bindings::EventAmount,
) {
    use crate::TriggerEventKind;
    let kept = matches!(
        trigger.spec.event,
        TriggerEventKind::LifeGain | TriggerEventKind::LifeChange
    ) && reads_no_value
        || counts_an_act(&trigger.spec);
    if kept {
        *amount = event_amount(trigger, true, announcement);
    }
}

/// An act of a player that has a number (rule 603.2).
fn counts_an_act(spec: &crate::TriggerSpec) -> bool {
    matches!(
        spec.event,
        crate::TriggerEventKind::PlayerAction(action) if action.has_amount()
    ) && spec.subject == crate::TriggerSubject::Any
        && spec.additional_events.is_empty()
}

/// Only an unambiguous clash by the ability controller supplies its outcome.
pub(super) fn clash_outcome(
    trigger: &trigger::NodeTrigger,
    unconditional: bool,
    announcement: &ir::Announcement,
) -> bool {
    let mut expected = trigger::spec(
        crate::TriggerEventKind::PlayerAction(crate::PlayerAction::Clash),
        crate::TriggerSubject::Any,
    );
    expected.controller_scope = crate::TriggerControllerScope::SourceController;
    unconditional
        && trigger.spec == expected
        && trigger.alternatives.is_empty()
        && trigger.captures.is_none()
        && announcement.modes.is_none()
        // The amount is captured without a subsequent targeting decision.
        // Combining the two requires its own recipient continuation proof.
        && announcement.targets.is_empty()
}

/// The trigger's observation determines which amount the resolution can read.
pub(super) fn event_amount(
    trigger: &trigger::NodeTrigger,
    unconditional: bool,
    announcement: &ir::Announcement,
) -> super::super::bindings::EventAmount {
    use super::super::bindings::EventAmount;
    use crate::{TriggerEventKind, TriggerSubject};
    let spec = &trigger.spec;
    let single = trigger.alternatives.is_empty();
    // "Whenever one or more cards are ...": each matching change counts.
    if single
        && spec.event == TriggerEventKind::ZoneChange
        && spec.subject == TriggerSubject::SimultaneousMatching
        && spec.additional_events.is_empty()
        && trigger.captures.as_ref().is_none_or(Vec::is_empty)
    {
        return EventAmount::Counted;
    }
    // "Deal damage to your opponents ... for each opponent dealt damage".
    if let TriggerSubject::MatchingDamage(watch) = &spec.subject
        && watch.grouping == vizier_content_magic::DamageWatchGrouping::Batch
        && match watch.players {
            vizier_content_magic::DamagedPlayers::Any
            | vizier_content_magic::DamagedPlayers::Opponents
            | vizier_content_magic::DamagedPlayers::Others
            | vizier_content_magic::DamagedPlayers::SourceOwner
            | vizier_content_magic::DamagedPlayers::MoreLands => true,
            vizier_content_magic::DamagedPlayers::Controller
            | vizier_content_magic::DamagedPlayers::Attached
            | vizier_content_magic::DamagedPlayers::Excluded => false,
        }
    {
        return EventAmount::SeveralPlayers;
    }
    let life_amount = single
        && unconditional
        && matches!(
            spec.event,
            TriggerEventKind::LifeGain | TriggerEventKind::LifeChange
        )
        && spec.subject == TriggerSubject::Any
        && matches!(
            spec.controller_scope,
            crate::TriggerControllerScope::SourceController
                | crate::TriggerControllerScope::OpponentOfSourceController
                | crate::TriggerControllerScope::Any
        )
        && spec.additional_events.is_empty()
        && spec.observation_condition.is_none()
        && spec.object_filter.is_none()
        && trigger.captures.is_none()
        && announcement.modes.is_none();
    if life_amount
        || (single && unconditional && counts_an_act(spec) && trigger.captures.is_none())
        || (single && unconditional && counts_a_counter_change(spec))
        || each_damage_stores_an_amount(trigger)
        || (single
            && unconditional
            && spec.event == TriggerEventKind::BecomesMonstrous
            && trigger.captures.is_none())
        || (single
            && spec.event == TriggerEventKind::Damage
            && (event_subject::Role::of(trigger) == event_subject::Role::DamageDealer
                || matches!(
                    spec.subject,
                    TriggerSubject::SourceCombatDamage
                        | TriggerSubject::Source
                        | TriggerSubject::AttachedObject
                        | TriggerSubject::DamageRecipientSource
                        | TriggerSubject::DamageRecipientController
                        | TriggerSubject::DamageRecipientAttachedObject
                        | TriggerSubject::AttachedCreatureCombatDamage
                        | TriggerSubject::AttachedCombatDamageRecipient
                        | TriggerSubject::ControlledCreatureCombatDamage
                        | TriggerSubject::MatchingDamage(_)
                )
                || matches!(
                    spec.observation_condition,
                    Some(
                        crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_)
                    )
                )))
    {
        EventAmount::Available
    } else {
        EventAmount::Unstored(unstored_amount(spec.event))
    }
}

/// "Deals damage to a creature or opponent" and "damage is dealt to you or a
/// creature you control" are one ability for each kind of recipient. The
/// source observer and the watch of one pair both store the damage of their
/// own event.
fn each_damage_stores_an_amount(trigger: &trigger::NodeTrigger) -> bool {
    use crate::TriggerSubject;
    use vizier_content_magic::DamageWatchGrouping;
    !trigger.alternatives.is_empty()
        && std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|next| {
                next.event == crate::TriggerEventKind::Damage
                    && next.additional_events.is_empty()
                    && (matches!(
                        next.subject,
                        TriggerSubject::Source | TriggerSubject::SourceCombatDamage
                    ) || matches!(
                        &next.subject,
                        TriggerSubject::MatchingDamage(watch)
                            if watch.grouping == DamageWatchGrouping::EachPair
                    ))
            })
}

/// What the observer of an event lacks for a body that reads its amount.
fn unstored_amount(event: crate::TriggerEventKind) -> &'static str {
    use crate::TriggerEventKind as Event;
    if matches!(
        event,
        Event::CountersPlaced(_)
            | Event::AnyCountersPlaced
            | Event::CounterPlaced(_)
            | Event::CountersRemoved(_)
            | Event::AnyCountersRemoved
            | Event::CounterRemoved(_)
    ) {
        "number of counters of this change at its observer"
    } else if matches!(event, Event::LifeGain | Event::LifeChange) {
        "amount of a life change beside other parts of its trigger"
    } else if event == Event::Damage {
        "amount of this damage at its observer"
    } else if matches!(event, Event::PlayerAction(_)) {
        "number or result of this player act at its observer"
    } else {
        "amount of this event at its observer"
    }
}

fn bind_entry_amount(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut trigger::NodeTrigger,
    body: &NodeBody,
) -> Lowered<()> {
    use crate::{TriggerCapture, TriggerEventKind};
    if trigger.spec.event == TriggerEventKind::ZoneChange
        && let Some(measure) = lowering.spell_measure
    {
        // This one event amount belongs to the target predicate. The
        // resolution program still receives its normal target and controller.
        let bound = matches!(body.targets.as_slice(), [target]
            if matches!(&target.predicate, crate::TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Permanent
                    | vizier_content_magic::TargetObjectDomain::ControllerGraveyard
                    | vizier_content_magic::TargetObjectDomain::Graveyard,
                inputs, ..
            } if inputs.contains(&crate::TargetSpecPredicateInput::EventAmount)));
        if !bound
            || trigger.spec.subject != crate::TriggerSubject::Source
            || trigger.spec.to_zone != Some(crate::AbilityZone::Battlefield)
            || !trigger.spec.additional_events.is_empty()
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || trigger.spec.intervening_condition.is_some()
            || body.modes.is_some()
            || body.event_player.is_some()
            || body.spell_payment.is_some()
            || body.times_kicked.is_some()
            || body.event_amount_read
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("entry payment as the target's mana value limit"),
            ));
        }
        trigger.captures = Some(vec![measure]);
    }
    if let Some(count) = body.times_kicked {
        if trigger.spec.event != TriggerEventKind::ZoneChange
            || trigger.spec.subject != crate::TriggerSubject::Source
            || trigger.spec.to_zone != Some(crate::AbilityZone::Battlefield)
            || !trigger.spec.additional_events.is_empty()
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || trigger.spec.intervening_condition.is_some()
            // The count is the one integer that the entry supplies. Targets,
            // the controller and a token's definition bind as in any trigger.
            || body.modes.is_some()
            || body.event_player.is_some()
            || body.spell_payment.is_some()
            // The private hand continuation binds its owner, chooser and
            // quantity before asking the targeted player to discard.
            || (body.program.required_capabilities.contains(&vizier_rules::Capability::PlayerDecision)
                && (body.targets.len() != 1 || !super::entry_discard::bound(&body.program, count)))
            || body.program.parameters.iter().any(|parameter| {
                (parameter.value_type == vizier_rules::ValueType::Int) != (*parameter == count)
                    || parameter.value_type == vizier_rules::ValueType::Object
            })
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("entry kick count beside targets, tokens or a condition"),
            ));
        }
        trigger.captures = Some(vec![TriggerCapture::TimesKicked]);
    }
    Ok(())
}

/// A cast that no copy joins. A copy stores its controller only for the role
/// that the program names (rule 707.10).
fn casts_alone(spec: &crate::TriggerSpec) -> bool {
    spec.event == crate::TriggerEventKind::SpellCast
        && !spec
            .additional_events
            .contains(&crate::TriggerEventKind::SpellCopied)
}

#[cfg(test)]
mod clash_outcome_tests {
    use super::*;
    use crate::{PlayerAction, TriggerControllerScope, TriggerEventKind, TriggerSubject};

    #[test]
    fn only_the_controllers_single_clash_supplies_an_outcome() {
        let announcement: ir::Announcement = serde_json::from_value(serde_json::json!({
            "modes": null, "targets": []
        }))
        .unwrap();
        let mut spec = trigger::spec(
            TriggerEventKind::PlayerAction(PlayerAction::Clash),
            TriggerSubject::Any,
        );
        spec.controller_scope = TriggerControllerScope::SourceController;
        let original = trigger::NodeTrigger::single(spec, true);
        assert!(clash_outcome(&original, true, &announcement));
        assert!(!clash_outcome(&original, false, &announcement));
        let targeted: ir::Announcement = serde_json::from_value(serde_json::json!({
            "modes": null,
            "targets": [{
                "chooser": null, "constraints": [],
                "count": {"Exactly": {"args": 1, "kind": "Constant"}},
                "distribute": null, "filter": {"kind": "Any"},
                "kind": {"Object": {"kind": "Permanent", "zones": ["Battlefield"]}},
                "players": null, "slot": 0
            }]
        }))
        .unwrap();
        assert!(!clash_outcome(&original, true, &targeted));

        let mut changed = original.clone();
        changed.spec.event = TriggerEventKind::PlayerAction(PlayerAction::WinClash);
        assert!(!clash_outcome(&changed, true, &announcement));
        changed = original.clone();
        changed.spec.controller_scope = TriggerControllerScope::Any;
        assert!(!clash_outcome(&changed, true, &announcement));
        changed = original.clone();
        changed.alternatives.push(original.spec.clone());
        assert!(!clash_outcome(&changed, true, &announcement));
        changed = original.clone();
        changed.spec.additional_events.push(original.spec.event);
        assert!(!clash_outcome(&changed, true, &announcement));
        changed = original.clone();
        changed.captures = Some(Vec::new());
        assert!(!clash_outcome(&changed, true, &announcement));
    }
}
