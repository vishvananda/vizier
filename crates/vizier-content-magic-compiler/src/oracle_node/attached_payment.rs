//! A payment made by the controller of the observed attached permanent.
use super::super::{bindings, event_subject};
use super::{
    Capability, Extent, Lowered, Lowering, NodeCapability, Operation, QueryKind, Resolution, Scope,
    ValueType, branch, ir, payment, tests_payment,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instructions: &[ir::Instruction],
    index: usize,
) -> Option<Lowered<()>> {
    let instruction = &instructions[index];
    if let Some(payment) = scope.attached_payment.take() {
        return Some(attached_payment_consumer(
            lowering,
            scope,
            instruction,
            payment,
        ));
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            operation @ ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: true,
            },
    } = instruction
        && scope.resolution == Resolution::Triggered
        && scope.extent == Extent::Whole
        && index == 0
        && scope.emitter.body_is_empty()
        && (scope.subject_role == event_subject::Role::AttachedCombat
            // A payment without a consequence for declining, such as one
            // that copies the ability, takes the general payment path.
            || scope.subject_role == event_subject::Role::AttachedActivatedStackAbility
                && declines_with_effect(instructions.get(1)))
        && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice()
    {
        return Some(
            payment::fixed_mana(lowering, operation, symbols).map(|mana| {
                scope.attached_payment =
                    Some(bindings::AttachedPayment::ControllerMana(result.0, mana));
            }),
        );
    }
    if let ir::Instruction::Effect {
        result,
        operation:
            operation @ ir::Operation::PayCost {
                player,
                cost,
                optional: true,
            },
    } = instruction
        && scope.resolution == Resolution::Triggered
        && scope.extent == Extent::Whole
        && index == 0
        && instructions.len() == 2
        && scope.emitter.body_is_empty()
    {
        if matches!(player, ir::PlayerRef::EventSubject)
            && scope.event_player == bindings::EventPlayer::TurnPlayer
            && scope.observed_permanent == Some(event_subject::ObservedPermanent::StepHost)
            && let Some(payment) = step_sacrifice(result.0, cost)
        {
            scope.attached_payment = Some(payment);
            return Some(Ok(()));
        }
        let tap_controller = matches!(player, ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject))
            && scope.subject_role == event_subject::Role::AttachedTapped
            && scope.observed_permanent == Some(event_subject::ObservedPermanent::Host);
        if tap_controller && let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() {
            let lowered = (|| {
                let mana = payment::fixed_mana(lowering, operation, symbols)?;
                // SubjectController payment reads this captured object, so
                // the consequence reads its controller from the same object.
                let object = scope.emitter.parameter(ValueType::Object);
                let controller = scope.emitter.register(ValueType::Player);
                scope.emitter.require(Capability::ControllerQuery);
                scope.emitter.push(Operation::Query {
                    out: controller,
                    kind: QueryKind::Controller,
                    inputs: vec![object],
                });
                scope.attached_payment_player = Some(controller);
                scope.uses_attached_object = true;
                scope.attached_payment = Some(bindings::AttachedPayment::Mana(result.0, mana));
                Ok(())
            })();
            return Some(lowered);
        }
    }
    None
}

/// A step can offer the observed host itself, or one permanent of a
/// specified type other than that host. The controller constraint belongs
/// to the sacrifice procedure (CR 701.21a).
fn step_sacrifice(receipt: u32, cost: &ir::Cost) -> Option<bindings::AttachedPayment> {
    let [ir::CostPart::Sacrifice { objects, choose }] = cost.parts.as_slice() else {
        return None;
    };
    if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject)) && choose.is_none() {
        return Some(bindings::AttachedPayment::Sacrifice(receipt));
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return None;
    };
    let ([
        ir::ObjectFilter::CardType(kind),
        ir::ObjectFilter::Not(excluded),
    ]
    | [
        ir::ObjectFilter::Not(excluded),
        ir::ObjectFilter::CardType(kind),
    ]) = parts.as_slice()
    else {
        return None;
    };
    if !matches!(choose, Some(ir::Count::Exactly(ir::Expr::Constant(1))))
        || !matches!(
            excluded.as_ref(),
            ir::ObjectFilter::SameObject(ir::ObjectRef::EventSubject)
        )
    {
        return None;
    }
    Some(bindings::AttachedPayment::SacrificeOther(
        receipt,
        super::super::vocabulary::permanent_type(kind)?,
    ))
}

/// Whether the instruction after the payment does something when it is
/// declined.
fn declines_with_effect(next: Option<&ir::Instruction>) -> bool {
    matches!(
        next,
        Some(ir::Instruction::If { otherwise, .. }) if !otherwise.instructions.is_empty()
    )
}

/// Consume only the receipt produced by the preceding attached payment.
fn attached_payment_consumer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    payment: bindings::AttachedPayment,
) -> Lowered<()> {
    let result = match &payment {
        bindings::AttachedPayment::Sacrifice(result)
        | bindings::AttachedPayment::SacrificeOther(result, _)
        | bindings::AttachedPayment::Mana(result, _)
        | bindings::AttachedPayment::ControllerMana(result, _) => *result,
    };
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("attached payment receipt"),
        ));
    };
    if let bindings::AttachedPayment::ControllerMana(_, mana) = payment {
        let Some(negated) = tests_payment(condition, &ir::ResultId(result)) else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("record of this payment"),
            ));
        };
        let (paid, declined) = if negated {
            (otherwise, then)
        } else {
            (then, otherwise)
        };
        if !scope.final_step || scope.payment.is_some() || scope.payment_alternate.is_some() {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Slot("payment decision"),
            ));
        }
        scope.attached_combat_payment = scope.subject_role == event_subject::Role::AttachedCombat;
        let extent = std::mem::replace(&mut scope.extent, Extent::Whole);
        let paid_result = super::body::lower_program(lowering, scope, paid);
        scope.extent = extent;
        scope.attached_combat_payment = false;
        paid_result?;
        let mut alternate = Scope {
            resolution: Resolution::Triggered,
            bindings: bindings::Bindings::with_source(),
            ..Scope::default()
        };
        super::body::lower_program(lowering, &mut alternate, declined)?;
        let paid_program = scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::TriggerResolution);
        let alternate_program = alternate
            .emitter
            .finish(vizier_rules::ProgramKind::TriggerResolution);
        let expected = if scope.subject_role == event_subject::Role::AttachedCombat {
            vizier_content_magic::attached_trigger_programs::remove_attached_combatant()
        } else {
            vizier_content_magic::attached_trigger_programs::counter_activated_ability()
        };
        if scope.attached_combat_tap
            || paid_program != expected
            || alternate_program
                != crate::compiler_effects::source_bool_action_program(
                    vizier_rules::ActionKind::DestroyObject,
                    true,
                    vizier_rules::ProgramKind::TriggerResolution,
                )
        {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("payment branch continuation"),
            ));
        }
        scope.payment_alternate = Some(alternate_program);
        if scope.subject_role == event_subject::Role::AttachedCombat {
            scope.uses_attached_object = true;
        }
        scope.payment = Some(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::Fixed(mana),
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
        return Ok(());
    }
    if tests_payment(condition, &ir::ResultId(result)) != Some(true)
        || !otherwise.instructions.is_empty()
        || then.instructions.is_empty()
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Binding("attached payment receipt"),
        ));
    }
    // The step player and the host are different event inputs. Bind the
    // original incarnation before lowering its resolution-time properties.
    if matches!(&payment, bindings::AttachedPayment::SacrificeOther(..)) {
        scope.event_player =
            bindings::EventPlayer::Read(scope.emitter.parameter(ValueType::Player));
        scope.event_subject = Some(scope.emitter.parameter(ValueType::Object));
    }
    let operations = branch(lowering, scope, "then", then)?;
    if scope.payment.is_some()
        || scope.controller_sacrifice.is_some()
        || scope.optional_resolution
        || scope.object_choice.is_some()
    {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("a payment inside another payment decision"),
        ));
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    match payment {
        bindings::AttachedPayment::Sacrifice(_) | bindings::AttachedPayment::SacrificeOther(..) => {
            let predicate = if let bindings::AttachedPayment::SacrificeOther(_, kind) = payment {
                crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![kind])
            } else {
                scope.emitter.parameter(ValueType::Object);
                crate::TargetSpecPredicate::Permanent
            };
            scope.event_subject_read = true;
            scope.controller_sacrifice = Some(Box::new(crate::ResolutionSacrificeSpec {
                unless_opponent_counters: None,
                predicate,
                controller: crate::TriggerPlayer::ActivePlayer,
                chooser: crate::ResolutionSacrificeChooser::Controller,
                exclude_source: false,
                source_only: false,
                minimum: 0,
                effect_on: crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable,
            }));
        }
        bindings::AttachedPayment::Mana(_, mana) => {
            scope.payment = Some(crate::ResolutionPaymentSpec {
                cost: crate::ResolutionPaymentCostSpec::Fixed(mana),
                payer: crate::TriggerPlayer::SubjectController,
                effect_on: crate::ResolutionPaymentOutcome::Declined,
                repetition: crate::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            });
        }
        bindings::AttachedPayment::ControllerMana(..) => unreachable!(),
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn step_payment_excludes_the_event_object_only_for_one_other_permanent() {
    use serde_json::json;
    let payment = |count: i64, excluded: &str| {
        let cost: ir::Cost = serde_json::from_value(json!({
            "parts":[{"Sacrifice":{
                "choose":{"Exactly":{"kind":"Constant","args":count}},
                "objects":{"kind":"Zone","args":{
                    "scope":{"Shared":"Battlefield"},
                    "kind":"Permanent",
                    "filter":{"kind":"AllOf","args":[
                        {"kind":"CardType","args":"Creature"},
                        {"kind":"Not","args":{"kind":"SameObject","args":{"kind":excluded}}}
                    ]}
                }}
            }}]
        }))
        .unwrap();
        step_sacrifice(12, &cost)
    };
    assert!(matches!(
        payment(1, "EventSubject"),
        Some(bindings::AttachedPayment::SacrificeOther(
            12,
            crate::PermanentType::Creature
        ))
    ));
    assert!(payment(2, "EventSubject").is_none());
    assert!(payment(1, "Source").is_none());
}
