//! Read compatibility for v3 source bundles; no separate effect lowering.

use std::borrow::Cow;

use super::{ComplianceError, positive_i64_operand, proto, rule_key_operand};

pub(super) fn normalize(
    ability: &proto::AbilityDefinition,
) -> Result<Cow<'_, proto::AbilityDefinition>, ComplianceError> {
    let [operation] = ability.operations.as_slice() else {
        return Ok(Cow::Borrowed(ability));
    };
    let (immediate, amount, payload, timing) = match operation.operation_key.as_str() {
        "deal_damage_and_destroy_source_next_end_step" => {
            let [target, amount] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "legacy scheduled damage requires target and amount",
                ));
            };
            if rule_key_operand(target) != Some("target") || ability.taps_source {
                return Err(ComplianceError::unsupported(
                    "legacy scheduled damage requires target and a non-tap cost",
                ));
            }
            (
                "deal_damage",
                amount,
                operation_with_keys("destroy", &["source"]),
                Some(proto::ActivationTiming {
                    kind: proto::activation_timing::Kind::ContinuouslyControlledSinceTurnStart
                        .into(),
                    ..Default::default()
                }),
            )
        }
        "prevent_damage_and_return_source_next_end_step" => {
            let [target, any, amount] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "legacy scheduled prevention requires target, any and amount",
                ));
            };
            if rule_key_operand(target) != Some("target") || rule_key_operand(any) != Some("any") {
                return Err(ComplianceError::unsupported(
                    "legacy scheduled prevention requires any target",
                ));
            }
            (
                "prevent_damage",
                amount,
                operation_with_keys("move", &["source", "owner_hand"]),
                None,
            )
        }
        _ => return Ok(Cow::Borrowed(ability)),
    };
    if ability.activation_timing.is_some() || !ability.scheduled_effects.is_empty() {
        return Err(ComplianceError::invalid(
            "legacy scheduled operations cannot also specify timing or schedules",
        ));
    }
    positive_i64_operand(amount, "legacy scheduled amount")?;
    let mut normalized = ability.clone();
    let mut operation = operation_with_keys(immediate, &["target"]);
    operation.operands.push(amount.clone());
    normalized.operations = vec![operation];
    normalized.activation_timing = timing;
    normalized.scheduled_effects = vec![proto::ScheduledEffect {
        next_step: proto::Step::End.into(),
        effect: Some(payload),
    }];
    Ok(Cow::Owned(normalized))
}

fn operation_with_keys(key: &str, operands: &[&str]) -> proto::TypedOperation {
    proto::TypedOperation {
        operation_key: key.to_owned(),
        operands: operands
            .iter()
            .map(|key| proto::Value {
                kind: Some(proto::value::Kind::RuleKey((*key).to_owned())),
            })
            .collect(),
    }
}
