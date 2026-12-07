//! Decode scheduling metadata once, before the shared compiler owns lowering.

use super::{AbilityAst, ActivationTiming, ComplianceError, EffectSpec, proto, rule_key_operand};
use vizier_content_magic::EffectPrimitive;
use vizier_content_magic::{
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject, DamageSourceSpec,
    EffectRecipient, NumberExpr, PreventedDamageKind, ScheduleBoundaryKind, TargetChooser,
    TargetSpecPredicate, TriggerStep, ZoneMoveDestination,
};

pub(super) fn apply(
    definition: &proto::AbilityDefinition,
    ast: &mut AbilityAst,
) -> Result<(), ComplianceError> {
    let AbilityAst::ActivatedEffects {
        activation,
        targets,
        effects,
        duration,
        mode_choice,
        ..
    } = ast
    else {
        return Err(ComplianceError::invalid("expected an activated ability"));
    };
    if let Some(timing) = &definition.activation_timing {
        if activation.timing != ActivationTiming::Any {
            return Err(ComplianceError::invalid(
                "activation timing is already specified by the operation",
            ));
        }
        activation.timing = decode_timing(timing)?;
    }
    if definition.scheduled_effects.is_empty() {
        return Ok(());
    }
    let [scheduled] = definition.scheduled_effects.as_slice() else {
        return Err(ComplianceError::unsupported(
            "multiple scheduled companions are not supported",
        ));
    };
    // The source-schedule compiler accepts an ordered sequence on one any-target
    // binding. Validate that cold input contract; do not build IR here.
    let target_supported = matches!(targets.as_slice(), [target] if
        target.minimum == 1 && target.maximum == 1 && target.distinct
        && target.predicate == TargetSpecPredicate::Any
        && target.chooser == TargetChooser::AbilityController);
    if !target_supported
        || duration.is_some()
        || mode_choice.is_some()
        || effects.is_empty()
        || !effects.iter().all(source_schedule_immediate)
    {
        return Err(ComplianceError::unsupported(
            "unsupported immediate effects for a source schedule",
        ));
    }
    effects.push(decode_payload(scheduled)?);
    Ok(())
}

fn source_schedule_immediate(effect: &EffectSpec) -> bool {
    matches!(
        effect,
        EffectSpec::Primitive(
            EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(_),
                recipient: EffectRecipient::Target
            } | EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::Next(NumberExpr::Constant(_)),
                subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
                source: DamageSourceSpec::Any,
                kind: PreventedDamageKind::Any,
                rider: DamagePreventionRider::None,
            }
        )
    )
}

fn decode_payload(scheduled: &proto::ScheduledEffect) -> Result<EffectSpec, ComplianceError> {
    let boundary = match proto::Step::try_from(scheduled.next_step) {
        Ok(proto::Step::End) => ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::End),
        Ok(proto::Step::EndOfCombat) => {
            ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::EndOfCombat)
        }
        Ok(proto::Step::Draw) => {
            ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::Draw)
        }
        _ => {
            return Err(ComplianceError::unsupported(
                "unsupported scheduled boundary",
            ));
        }
    };
    let payload = scheduled
        .effect
        .as_ref()
        .ok_or_else(|| ComplianceError::invalid("missing scheduled payload"))?;
    match (payload.operation_key.as_str(), payload.operands.as_slice()) {
        ("destroy", [source]) if rule_key_operand(source) == Some("source") => {
            Ok(EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: None,
                effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                    subject: vizier_content_magic::EffectRecipient::Source,
                    action: vizier_content_magic::ScheduledObjectAction::Destroy {
                        condition: None,
                    },
                },
            })
        }
        ("move", [source, destination])
            if rule_key_operand(source) == Some("source")
                && rule_key_operand(destination) == Some("owner_hand") =>
        {
            Ok(EffectSpec::ScheduleEffect {
                boundary,
                unless_paid: None,
                effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                    subject: vizier_content_magic::EffectRecipient::Source,
                    action: vizier_content_magic::ScheduledObjectAction::Move(
                        ZoneMoveDestination::OwnerHand,
                    ),
                },
            })
        }
        _ => Err(ComplianceError::unsupported(
            "unsupported scheduled payload",
        )),
    }
}

fn decode_timing(timing: &proto::ActivationTiming) -> Result<ActivationTiming, ComplianceError> {
    use proto::activation_timing::Kind;
    let kind = Kind::try_from(timing.kind)
        .map_err(|_| ComplianceError::invalid("unknown activation timing tag"))?;
    if kind != Kind::Step && (timing.step != 0 || timing.on_activators_turn) {
        return Err(ComplianceError::invalid(
            "step operands require step activation timing",
        ));
    }
    Ok(match kind {
        Kind::Any => ActivationTiming::Any,
        Kind::ControllerTurn => ActivationTiming::ControllerTurn,
        Kind::Sorcery => ActivationTiming::Sorcery,
        Kind::OpponentTurnBeforeAttackers => ActivationTiming::OpponentTurnBeforeAttackers,
        Kind::Combat => ActivationTiming::Combat,
        Kind::ContinuouslyControlledSinceTurnStart => {
            ActivationTiming::ContinuouslyControlledSinceTurnStart
        }
        Kind::Step => ActivationTiming::during_step(
            match proto::Step::try_from(timing.step) {
                Ok(proto::Step::Upkeep) => TriggerStep::Upkeep,
                Ok(proto::Step::Draw) => TriggerStep::Draw,
                Ok(proto::Step::BeginningOfCombat) => TriggerStep::BeginningOfCombat,
                Ok(proto::Step::EndOfCombat) => TriggerStep::EndOfCombat,
                Ok(proto::Step::End) => TriggerStep::End,
                _ => return Err(ComplianceError::unsupported("unsupported activation step")),
            },
            timing.on_activators_turn,
        ),
        Kind::Unspecified => {
            return Err(ComplianceError::invalid("missing activation timing kind"));
        }
    })
}
