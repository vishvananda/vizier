use vizier_content_magic::{ActivationCondition, ActivationConditionValue, IntegerComparison};

use super::{ComplianceError, proto};

pub(super) fn from_proto(
    ability: &proto::AbilityDefinition,
) -> Result<Vec<ActivationCondition>, ComplianceError> {
    let mut conditions = ability
        .activation_conditions
        .iter()
        .map(|condition| {
            let value = match condition.value_key.as_str() {
                "activator_hand_size" => ActivationConditionValue::ActivatorHandSize,
                "activator_controls_creature_with_flying" => {
                    ActivationConditionValue::ActivatorControlsCreatureWithFlying
                }
                _ => {
                    return Err(ComplianceError::unsupported(
                        "local activation condition value is outside the portable vocabulary",
                    ));
                }
            };
            let comparison = match condition.comparison_key.as_str() {
                "equal" => IntegerComparison::Equal,
                "not_equal" => IntegerComparison::NotEqual,
                "less_than" => IntegerComparison::LessThan,
                "less_than_or_equal" => IntegerComparison::LessThanOrEqual,
                "greater_than" => IntegerComparison::GreaterThan,
                "greater_than_or_equal" => IntegerComparison::GreaterThanOrEqual,
                _ => {
                    return Err(ComplianceError::unsupported(
                        "local activation condition comparison is outside the portable vocabulary",
                    ));
                }
            };
            if condition.operand < 0 {
                return Err(ComplianceError::invalid(
                    "local activation condition operand must be nonnegative",
                ));
            }
            Ok(ActivationCondition {
                value,
                comparison,
                operand: condition.operand,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    conditions.sort_unstable();
    conditions.dedup();
    Ok(conditions)
}
