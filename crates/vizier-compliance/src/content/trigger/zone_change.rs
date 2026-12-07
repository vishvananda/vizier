use super::{
    ComplianceError, EffectSpec, SourceTapCondition, StructuredAbility, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSpec,
    TriggerSubject, ability_ordinal, boolean_operand, permanent_type_operand, positive_i64_operand,
    proto, rule_key_operand, trigger_ast, zone_operand,
};

pub(super) fn decode(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let (
        from,
        to,
        permanent_type,
        controller,
        exclude_source,
        reason,
        effect,
        player,
        amount,
        subject,
    ) = match operation.operands.as_slice() {
        [
            from,
            to,
            permanent_type,
            controller,
            exclude_source,
            reason,
            effect,
            player,
            amount,
        ] => (
            from,
            to,
            permanent_type,
            controller,
            exclude_source,
            reason,
            effect,
            player,
            amount,
            None,
        ),
        [
            from,
            to,
            permanent_type,
            controller,
            exclude_source,
            reason,
            effect,
            player,
            amount,
            subject,
        ] => (
            from,
            to,
            permanent_type,
            controller,
            exclude_source,
            reason,
            effect,
            player,
            amount,
            Some(subject),
        ),
        _ => {
            return Err(ComplianceError::invalid(
                "local zone-change trigger requires nine or ten typed operands",
            ));
        }
    };
    if operation.operation_key != "zone_change_trigger" {
        return Err(ComplianceError::unsupported(
            "local trigger is outside the implemented portable vocabulary",
        ));
    }
    let source_only = match subject.map(rule_key_operand) {
        None => false,
        Some(Some("source")) => true,
        _ => return Err(ComplianceError::invalid("invalid local trigger subject")),
    };
    let trigger = TriggerSpec {
        event: TriggerEventKind::ZoneChange,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
        activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: zone_operand(from)?,
        to_zone: zone_operand(to)?,
        zone_change_reason: match rule_key_operand(reason) {
            Some("any") => vizier_content_magic::ZoneChangeReasonFilter::Any,
            Some("sacrifice") => vizier_content_magic::ZoneChangeReasonFilter::Sacrifice,
            Some("not_sacrifice") => vizier_content_magic::ZoneChangeReasonFilter::NotSacrifice,
            _ => {
                return Err(ComplianceError::invalid(
                    "local trigger has an invalid zone-change reason filter",
                ));
            }
        },
        object_filter: if source_only {
            None
        } else {
            Some(TargetSpecPredicate::PermanentTypes(vec![
                permanent_type_operand(permanent_type)?,
            ]))
        },
        controller_scope: match rule_key_operand(controller) {
            Some("any") => TriggerControllerScope::Any,
            Some("source_controller") => TriggerControllerScope::SourceController,
            _ => {
                return Err(ComplianceError::invalid(
                    "local trigger has an invalid controller scope",
                ));
            }
        },
        exclude_source: boolean_operand(exclude_source)?,
        subject: if source_only {
            TriggerSubject::Source
        } else {
            TriggerSubject::Any
        },
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    let player = match rule_key_operand(player) {
        Some("ability_controller") => TriggerPlayer::AbilityController,
        Some("subject_controller") => TriggerPlayer::SubjectController,
        _ => {
            return Err(ComplianceError::invalid(
                "local trigger has an invalid player selector",
            ));
        }
    };
    let amount = positive_i64_operand(amount, "local trigger effect amount")?;
    let effect = match rule_key_operand(effect) {
        Some("gain_life") => EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife { player, amount },
        },
        Some("may_gain_life") => EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::MayGainLife { player, amount },
        },
        Some("deal_damage") => EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::DealDamage { player, amount },
        },
        Some("draw") => EffectSpec::TriggerPlayerDraw {
            player,
            count: u32::try_from(amount).map_err(|_| {
                ComplianceError::invalid("local trigger draw count exceeds the supported bound")
            })?,
        },
        _ => {
            return Err(ComplianceError::unsupported(
                "local trigger effect is outside the implemented portable vocabulary",
            ));
        }
    };
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: trigger_ast(trigger, effect),
    })
}
