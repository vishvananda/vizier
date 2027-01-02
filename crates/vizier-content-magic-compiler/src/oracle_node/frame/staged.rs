use super::{
    Lowered, Lowering, NodeActivation, NodeBody, NodeCapability, TYPE, check_library_activation,
    ir, noted_mana,
};
pub(super) fn check(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    activation: &NodeActivation,
    body: &NodeBody,
) -> Lowered<()> {
    if !super::super::flow::ownership::valid_activation(activation, body.payment_alternate.as_ref())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("ownership exchange source cost"),
        ));
    }
    if !super::super::aura_group::valid_activation(activation, &body.program) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("linked exile group activation"),
        ));
    }
    if body.linked_payment && !super::super::linked_payment::valid_activation(activation, body) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("linked exile payment activation"),
        ));
    }
    noted_mana::check(lowering, ability, activation, body)?;
    check_library_activation(lowering, ability, activation, body)?;
    Ok(())
}

use super::NodeTrigger;
fn bind_combined_pair(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut NodeTrigger,
) -> Lowered<()> {
    use crate::{TriggerEventKind, TriggerSubject};
    // A creature put onto the battlefield blocking did not itself
    // block, but the attacker can become blocked by it. The two
    // deployed observers have the same opposite-object payload.
    if trigger.spec.event != TriggerEventKind::CombatBlock
        || trigger.spec.subject != TriggerSubject::Any
        || !trigger.alternatives.is_empty()
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("combined block pair"),
        ));
    }
    trigger.spec.subject = TriggerSubject::CombatAttacker;
    let mut blocking = trigger.spec.clone();
    blocking.event = TriggerEventKind::CreatureBlocks;
    blocking.subject = TriggerSubject::CombatBlocker;
    trigger.alternatives.push(blocking);
    Ok(())
}

fn life_loss(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &NodeTrigger,
    body: &NodeBody,
    guarded: bool,
) -> Lowered<()> {
    let repeated_life_loss = body.payment.as_ref().is_some_and(|payment| {
        payment.repetition == crate::ResolutionPaymentRepetition::ForEachLifeLost
    });
    let life_loss_event = trigger.spec.event == crate::TriggerEventKind::LifeChange;
    // An event whose amount no instruction reads captures nothing, so the
    // ability can have targets, modes and guards as after any other event.
    if !repeated_life_loss && !body.event_amount_read {
        return Ok(());
    }
    // The repeat-payment contract consumes the amount outside the program.
    // A direct read instead receives one integer in the resolution program.
    let direct = body.event_amount_read
        && body.payment.is_none()
        && body.controller_sacrifice.is_none()
        && body.number_choice.is_none();
    if (repeated_life_loss || life_loss_event)
        && (repeated_life_loss == direct
            || !life_loss_event
            || trigger.spec.subject != crate::TriggerSubject::Any
            // Only "you" repeats a payment for each life lost.
            || (repeated_life_loss
                && trigger.spec.controller_scope
                    != crate::TriggerControllerScope::SourceController)
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || guarded
            || !body.targets.is_empty()
            || body.modes.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("life lost event amount"),
        ));
    }
    Ok(())
}

pub(super) fn trigger_inputs(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut NodeTrigger,
    body: &NodeBody,
    guarded: bool,
    tested_at_event: bool,
) -> Lowered<()> {
    // The deployed cleanup scheduler resumes this same departure definition.
    // Its capture schema admits only this event and an unguarded trigger.
    if body.program.operations.iter().any(|op| {
        matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateMarkedLandCounterCleanup,
                ..
            }
        )
    }) {
        let mut expected = super::trigger::spec(
            crate::TriggerEventKind::ZoneChange,
            crate::TriggerSubject::Source,
        );
        expected.from_zone = Some(crate::AbilityZone::Battlefield);
        expected.to_zone = Some(crate::AbilityZone::Graveyard);
        if trigger.spec != expected
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || guarded
            || body.modes.is_some()
            || !body.targets.is_empty()
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("counter cleanup departure registration"),
            ));
        }
    }
    if body.combined_pair_read {
        bind_combined_pair(lowering, ability, trigger)?;
    }
    if body.pair_members_read {
        if trigger.captures.is_some() {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("block pair members beside another capture"),
            ));
        }
        trigger.captures = Some(vec![crate::TriggerCapture::BlockPairMembers]);
    }
    // A direct read of the amount keeps it beside an event condition.
    let repeats = body.payment.as_ref().is_some_and(|payment| {
        payment.repetition == crate::ResolutionPaymentRepetition::ForEachLifeLost
    });
    life_loss(
        lowering,
        ability,
        trigger,
        body,
        guarded && (repeats || !tested_at_event),
    )?;
    if body.scheduled_successor_return
        && (guarded
            || trigger.spec.event != crate::TriggerEventKind::ZoneChange
            || trigger.spec.subject != crate::TriggerSubject::DamagedBySourceThisTurn
            || trigger.spec.from_zone != Some(crate::AbilityZone::Battlefield)
            || trigger.spec.to_zone != Some(crate::AbilityZone::Graveyard)
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some()
            || !body.targets.is_empty()
            || body.modes.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("scheduled damage death predecessor"),
        ));
    }
    let history =
        trigger.captures.as_deref() == Some(&[crate::TriggerCapture::DamagedBySourceThisTurnDied]);
    if history != body.damage_death_return
        || (history
            && (body.scheduled.is_none() || !body.targets.is_empty() || body.modes.is_some()))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("damage death history consumer"),
        ));
    }
    if vizier_content_magic::SnowManaBonus::decode(&body.program).is_some() {
        super::bind_mana_activation(lowering, ability, trigger, guarded)?;
    }
    Ok(())
}

pub(super) fn bind_objects(
    body: &mut NodeBody,
    target_payment: bool,
    event_read: bool,
    observed: Option<super::super::event_subject::ObservedPermanent>,
) {
    if target_payment {
        body.resolution_objects = vec![crate::ResolutionObjectSpec::TargetGroup(1)];
    }
    if body.linked_payment {
        body.resolution_objects = vec![crate::ResolutionObjectSpec::Source];
    }
    if event_read && observed == Some(super::super::event_subject::ObservedPermanent::StepHost) {
        body.observed_permanent = observed;
        body.uses_attached_object = true;
    }
}

pub(super) fn counter_payment(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
    activation: &mut NodeActivation,
    body: &NodeBody,
) -> Lowered<bool> {
    // The runtime binds the removed total only for this exact single cost.
    // Its source capture is valid even when payment removed its last counter.
    let counter_mana = body.distributed_counter_mana;
    if !counter_mana
        && activation
            .additional_costs
            .iter()
            .any(|cost| matches!(cost, crate::AdditionalCostSpec::RemoveCounters { .. }))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("a distributed counter removal whose number nothing reads"),
        ));
    }
    if counter_mana {
        let mut expected = super::activation::empty();
        expected
            .additional_costs
            .clone_from(&activation.additional_costs);
        if *activation != expected
            || !matches!(cost.parts.as_slice(), [ir::CostPart::RemoveCounters { .. }])
            || !matches!(
                activation.additional_costs.as_slice(),
                [crate::AdditionalCostSpec::RemoveCounters { .. }]
            )
        {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("a distributed counter removal beside another cost"),
            ));
        }
        activation.mana_cost = Some(crate::ManaCostExpr {
            symbols: Vec::new(),
        });
    }
    Ok(counter_mana)
}

/// "Remove X counters: Add X mana": the payment removes the counters as it
/// activates the mana ability, and the program reads their number.
pub(super) fn announced_mana_counters(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    activation: &mut NodeActivation,
    body: &mut NodeBody,
    mana_program: &mut Option<vizier_rules::ProgramKind>,
) -> Lowered<()> {
    let removed_kind = |part: &crate::AdditionalCostSpec| match part {
        crate::AdditionalCostSpec::RemoveSourceCounters {
            counter,
            count: crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
        } => Some(*counter),
        crate::AdditionalCostSpec::Sacrifice(_)
        | crate::AdditionalCostSpec::Exile(_)
        | crate::AdditionalCostSpec::Exhaust(_)
        | crate::AdditionalCostSpec::PayLife(_)
        | crate::AdditionalCostSpec::GainLife { .. }
        | crate::AdditionalCostSpec::RemoveCounters { .. }
        | crate::AdditionalCostSpec::RemoveSourceCounters { .. }
        | crate::AdditionalCostSpec::PutSourceCounters { .. }
        | crate::AdditionalCostSpec::Extension(_) => None,
    };
    // The named color is the first integer input. Another one is X.
    let numbers = body
        .program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
        .count();
    if numbers <= usize::from(!body.mana_kinds.is_empty()) {
        return Ok(());
    }
    let Some(counter) = activation.additional_costs.iter().find_map(removed_kind) else {
        return Ok(());
    };
    // A source that neither taps nor takes mana could be used without end.
    let bounded = activation.taps_source
        || activation
            .mana_cost
            .as_ref()
            .is_some_and(|cost| !cost.symbols.is_empty());
    if activation.additional_costs.len() != 1 || !bounded || body.payment.is_some() {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("counted mana beside this activation cost"),
        ));
    }
    activation.additional_costs.clear();
    // The payment with a counted removal reads a resolution program.
    *mana_program = Some(vizier_rules::ProgramKind::Resolution);
    body.payment = Some(Box::new(crate::compiler_storage_counters::counter_payment(
        counter,
    )));
    Ok(())
}

pub(super) fn finish_payment(
    lowering: &mut Lowering,
    program: &ir::Program,
    mut scope: super::Scope,
    targets: Vec<crate::TargetSpec>,
    frame: super::Frame,
    modal: bool,
    complete_hand: bool,
) -> Lowered<NodeBody> {
    let activated = !modal && !complete_hand && matches!(frame, super::Frame::Activated { .. });
    if let Some((color, restriction, complete)) = scope.counter_mana_conversion.take() {
        if complete
            && activated
            && targets == vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)]
        {
            let mut result = NodeBody::from_program(
                vizier_content_magic::counter_mana_convert_program::program(color),
            );
            result.distributed_counter_mana = true;
            result.targets = targets;
            result.mana_restriction = Some(restriction);
            result.keyword_actions = scope.keyword_actions;
            return Ok(result);
        }
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("counter mana conversion operands"),
        ));
    }

    if let Some(stage) = scope.exile_payment.take() {
        if !modal
            && !complete_hand
            && scope.payment.is_none()
            && let Some(body) = stage.finish(targets)
        {
            return Ok(body);
        }
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("exile payment captures"),
        ));
    }
    unreachable!("payment already selected")
}

pub(super) fn shares_attached_host(trigger: &super::NodeTrigger) -> bool {
    use crate::{TriggerEventKind, TriggerSubject};
    std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .any(|event| {
            event.event == TriggerEventKind::PermanentTapped
                && event.subject == TriggerSubject::AttachedObject
        })
}

pub(super) fn declaration_capture(trigger: &NodeTrigger, announcement: &ir::Announcement) -> bool {
    announcement.targets.is_empty()
        && announcement.modes.is_none()
        && trigger.captures.is_none()
        && trigger.spec
            == super::trigger::spec(
                crate::TriggerEventKind::AttackersDeclared,
                crate::TriggerSubject::Any,
            )
}
pub(super) fn subject_role(
    trigger: &NodeTrigger,
    unconditional: bool,
) -> super::super::event_subject::Role {
    use super::super::event_subject::Role;
    let role = Role::of(trigger);
    // A condition does not change which object the event names. So the
    // source stays the source, also a spell that was cast, and a trigger on
    // another cast keeps its spell unless its observer holds the condition
    // as a typed test.
    if unconditional
        || role.identifies_source()
        || role == Role::OwnCast
        || role == Role::TargetedPermanent
        || role == Role::TargetedPlayer
        // A condition that the observer itself holds leaves the event's
        // object named: the cast spell, or the activated ability.
        || matches!(
            role,
            Role::CastSpell
                | Role::ActivatedStackAbility
                | Role::AttachedActivatedStackAbility
                | Role::StackObject
        )
            && trigger.spec.intervening_condition.is_none()
    {
        role
    } else {
        Role::None
    }
}

/// Across a tap and another event, bind the aura separately from its host.
pub(super) fn check_tap_source(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &super::Scope,
) -> Lowered<()> {
    if scope.attached_tap_source && !scope.attached_tap_source_bound {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("source across attached tap events"),
        ));
    }
    Ok(())
}

pub(super) fn spent_x_cost(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    body: &NodeBody,
    activation: &NodeActivation,
    origin: &ir::ActivationOrigin,
) -> Lowered<()> {
    if super::action_kinds(&body.program)
        .contains(&vizier_rules::ActionKind::MayCastCreatureCardFaceDown)
    {
        // The runtime reads payment requirement zero as the mana spent on X.
        // No other cost component may share that requirement.
        let mut expected = super::activation::empty();
        expected.mana_cost = Some(crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Variable],
        });
        expected.timing = activation.timing;
        if *activation != expected || !matches!(origin, ir::ActivationOrigin::Ordinary) {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Binding("spent X activation payment"),
            ));
        }
    }
    Ok(())
}

pub(super) fn target_mana_cost(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    body: &NodeBody,
    activation: &NodeActivation,
) -> Lowered<()> {
    if matches!(
        body.payment.as_deref().map(|payment| &payment.cost),
        Some(crate::ResolutionPaymentCostSpec::DynamicGeneric(
            crate::ResolutionNumberExpression::ObjectManaValue { object_index: 0 }
        ))
    ) && (!matches!(activation.timing, crate::ActivationTiming::BeforeAttackers)
        || activation.source_disposition.leaves_battlefield()
        || activation.tracking != crate::ActivationTracking::None
        || !activation.additional_costs.is_empty()
        || activation.loyalty_cost.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("target mana payment activation"),
        ));
    }

    Ok(())
}

pub(super) fn attached_graveyard(
    host: Option<super::super::context::Host>,
    trigger: &NodeTrigger,
    announcement: &ir::Announcement,
) -> bool {
    trigger.spec.subject == crate::TriggerSubject::AttachedObject
        && trigger.spec.to_zone == Some(crate::AbilityZone::Graveyard)
        && host
            == Some(super::super::context::Host::Typed(
                crate::PermanentType::Creature,
            ))
        && announcement.targets.is_empty()
        && super::captures::event_successor_zone(trigger, true, announcement).is_some()
}

pub(super) fn check_return_group(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &super::Scope,
) -> Lowered<()> {
    if scope.attachment_return_group.is_some() {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("attachment target group"),
        ));
    }
    Ok(())
}

pub(super) fn check_walk_schedule(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &super::Scope,
) -> Lowered<()> {
    if scope.chosen_snow_landwalk {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("chosen landwalk schedule"),
        ));
    }
    Ok(())
}

pub(super) fn attached_departure(trigger: &NodeTrigger) -> bool {
    use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
    let spec = &trigger.spec;
    trigger.alternatives.is_empty()
        && spec.event == TriggerEventKind::ZoneChange
        && matches!(
            spec.subject,
            TriggerSubject::AttachedObject | TriggerSubject::AttachedObjectMatching
        )
        && spec.from_zone == Some(AbilityZone::Battlefield)
}

pub(super) fn check_parity_condition(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &super::NodeTrigger,
    conditional: bool,
) -> Lowered<()> {
    // The catalog's parity observation accepts no intervening condition.
    // Keep that admission boundary at the node frame as well.
    if matches!(
        trigger.spec.observation_condition.as_ref(),
        Some(crate::TriggerObservationCondition::SpellManaValueParity { .. })
    ) && (conditional || trigger.spec.intervening_condition.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Slot("spell parity with intervening condition"),
        ));
    }
    Ok(())
}

pub(super) fn needs_defender_controller(trigger: &super::NodeTrigger, body: &NodeBody) -> bool {
    trigger.captures.as_deref() == Some(&[crate::TriggerCapture::DefendingPlayer])
        && body.event_player.is_none()
        && body.targets.iter().any(|target| {
            matches!(
                target.predicate,
                crate::TargetSpecPredicate::DefendingPlayerCreature
                    | crate::TargetSpecPredicate::DefendingPlayerPermanentTypes(_)
            )
        })
}

pub(super) fn controlled_declaration(
    trigger: &NodeTrigger,
    announcement: &ir::Announcement,
) -> bool {
    announcement.targets.is_empty()
        && announcement.modes.is_none()
        && trigger.captures.is_none()
        && {
            let mut declaration = super::trigger::spec(
                crate::TriggerEventKind::AttackersDeclared,
                crate::TriggerSubject::Any,
            );
            declaration.controller_scope = crate::TriggerControllerScope::SourceController;
            trigger.spec == declaration
        }
}

pub(super) fn bind_library_controller(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &NodeTrigger,
    body: &mut NodeBody,
) -> Lowered<()> {
    let entry = trigger.spec.event == crate::TriggerEventKind::ZoneChange
        && trigger.spec.to_zone == Some(crate::AbilityZone::Battlefield);
    let chapter = lowering.saga == super::super::saga::Scope::Chapter
        && matches!(trigger.spec.event, crate::TriggerEventKind::SagaChapter(_));
    // An intervening "if" needs no refusal here. The engine tests it as the
    // ability resolves, before any library choice (rule 603.4).
    if !(entry || chapter) || trigger.spec.subject != crate::TriggerSubject::Source {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("library choice in trigger"),
        ));
    }
    // The resolution-choice owner restores the controller after
    // the entry or chapter event (rule 603.3a).
    if vizier_content_magic::inspected_top_reorder::decode(&body.program).is_none() {
        super::bind_controller(lowering, body)?;
    }
    Ok(())
}

pub(super) fn check_activation_x(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    frame: super::Frame,
    body: &NodeBody,
    nonzero_x: bool,
) -> Lowered<bool> {
    // Two deployed procedures enforce X >= 1 by their program, so their text
    // must state it. Another ability takes the trait from its text.

    let procedure_nonzero_x =
        vizier_content_magic::is_library_selection_draw_replacement(&body.program)
            || vizier_content_magic::library_mill_walk::matches_program(&body.program);
    if vizier_content_magic::library_mill_walk::matches_program(&body.program)
        && (!matches!(
            frame,
            super::Frame::Activated {
                variable_x: true,
                ..
            }
        ) || body.targets
            != [crate::ability_spec::one(
                crate::TargetSpecPredicate::OpponentPlayer,
            )])
    {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Binding("mill target and X")));
    }
    let announces = matches!(
        frame,
        super::Frame::Activated {
            variable_x: true,
            ..
        }
    );
    if procedure_nonzero_x && !nonzero_x || nonzero_x && !procedure_nonzero_x && !announces {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("minimum X that this ability does not enforce"),
        ));
    }
    Ok(nonzero_x && !procedure_nonzero_x)
}

pub(super) fn aura_successor(
    host: Option<super::super::context::Host>,
    trigger: &NodeTrigger,
    unconditional: bool,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> bool {
    use crate::{AbilityZone, TriggerSubject};
    (unconditional || trigger.spec.subject == TriggerSubject::AttachedObjectMatching)
        && trigger.spec.to_zone == Some(AbilityZone::Graveyard)
        && host
            == Some(super::super::context::Host::Typed(
                crate::PermanentType::Creature,
            ))
        && trigger.captures.is_none()
        && announcement.targets.is_empty()
        && matches!(
            body.instructions.first(),
            Some(ir::Instruction::Effect {
                operation: ir::Operation::Move {
                    objects: ir::ObjectSet::One(ir::ObjectRef::AuraAfterEnchantedLeft { .. }),
                    ..
                },
                ..
            })
        )
}
pub(super) fn beginning_combat(trigger: &NodeTrigger) -> bool {
    use crate::{TriggerEventKind, TriggerSubject};
    let spec = &trigger.spec;
    spec.event == TriggerEventKind::StepOrPhase
        && spec.step == Some(crate::TriggerStep::BeginningOfCombat)
        && spec.subject == TriggerSubject::Any
        && spec.controller_scope == crate::TriggerControllerScope::Any
        && spec.additional_events.is_empty()
        && spec.observation_condition.is_none()
        && spec.object_filter.is_none()
        && trigger.captures.is_none()
}

/// Check the completed trigger after binding the observed player and controller.
pub(super) fn finish_trigger(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut NodeTrigger,
    body: &mut NodeBody,
) -> Lowered<()> {
    use super::{bind_controller, has_preselected_library_choice, observes_other_player};
    use vizier_rules::ActionKind;
    // A lost-life capture serves a program that reads the amount or a payment
    // that repeats for each point.
    let amount_used = body.event_amount_read
        || body.payment.as_ref().is_some_and(|payment| {
            payment.repetition == crate::ResolutionPaymentRepetition::ForEachLifeLost
        });
    if trigger.spec.event == crate::TriggerEventKind::LifeChange && amount_used {
        trigger.captures = Some(vec![crate::TriggerCapture::LifeLost]);
    } else if trigger.spec.event == crate::TriggerEventKind::LifeGain && body.event_amount_read {
        trigger.captures = Some(vec![crate::TriggerCapture::LifeGained]);
    }
    // SearchRegion's optional choice is owned by the trigger controller.
    if body.single_library_search
        && body.optional_resolution
        && (trigger.spec.event != crate::TriggerEventKind::StepOrPhase
            || trigger.spec.subject != crate::TriggerSubject::Any
            || trigger.spec.controller_scope != crate::TriggerControllerScope::SourceController
            || !trigger.alternatives.is_empty()
            || trigger.captures.is_some())
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("optional step library choice"),
        ));
    }
    if needs_defender_controller(trigger, body) {
        bind_controller(lowering, body)?;
    } else if has_preselected_library_choice(body) || body.instruction_library_search {
        bind_library_controller(lowering, ability, trigger, body)?;
    } else if trigger.spec.event == crate::TriggerEventKind::PermanentTapped
        && trigger.spec.subject == crate::TriggerSubject::AttachedObject
    {
        // The controller of the Aura draws, even if another player
        // controls the creature that became tapped.
        bind_controller(lowering, body)?;
    } else if !trigger.alternatives.is_empty()
        && std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .any(observes_other_player)
    {
        // A shared body cannot read a player that only some events supply.
        bind_controller(lowering, body)?;
    }
    if let Some(spell) = body.cast_spell {
        // A caster-only capture replaces the stack object. A source
        // capture would bind the object input to the trigger source.
        // The engine gives a marked object parameter the source, and each
        // other one the next object of the event.
        let marked = body.program.operations.iter().find_map(|operation| {
            let vizier_rules::Operation::Capture {
                capture_tag: 0,
                value,
            } = operation
            else {
                return None;
            };
            body.program
                .captures
                .iter()
                .any(|c| c.tag == 0 && c.kind == vizier_rules::CaptureKind::SourceAtCreation)
                .then_some(*value)
        });
        let objects = body
            .program
            .parameters
            .iter()
            .copied()
            .filter(|p| p.value_type == vizier_rules::ValueType::Object && marked != Some(*p));
        let role = super::super::event_subject::Role::of(trigger);
        // The mana spent on the spell stands beside it when the program names
        // both by their event roles. Its capture was then given to the trigger
        // on a cast alone.
        let paid = |payment| {
            [
                (vizier_content_magic::EventRole::Amount, payment),
                (vizier_content_magic::EventRole::Object, spell),
            ]
            .iter()
            .all(|(role, value)| {
                vizier_content_magic::event_parameter(&body.program, *role) == Some(*value)
            })
        };
        // "When you cast this spell" supplies the spell too.
        let correct_role = (role.observes_spell()
            || role == super::super::event_subject::Role::OwnCast
            || body.spell_payment.is_some_and(paid))
            // The caster can stand beside the spell when the program names
            // both by their event roles (CR 603.2).
            && (body.event_player.is_none()
                || [
                    vizier_content_magic::EventRole::Player,
                    vizier_content_magic::EventRole::Object,
                ]
                .iter()
                .all(|role| {
                    vizier_content_magic::event_parameter(&body.program, *role).is_some()
                }))
            && body.spell_payment.is_none_or(paid)
            && !body.uses_attached_object
            // A spell named by its role can stand beside the source. Else it
            // is the only object input of the event.
            && (vizier_content_magic::event_parameter(
                &body.program,
                vizier_content_magic::EventRole::Object,
            ) == Some(spell)
                || objects.eq([spell]) && marked != Some(spell));
        if !correct_role {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("cast spell read beside the source or another event value"),
            ));
        }
    }
    // Recheck the completed trigger after binding the observed player.
    // The runtime must still offer the controller the whole-effect choice.
    if body.optional_resolution
        && body
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::DrawThenDiscardChosen,
            ))
        && !vizier_content_magic::controller_draw_discard::is_program(&body.program)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("optional draw and discard binding"),
        ));
    }
    Ok(())
}
