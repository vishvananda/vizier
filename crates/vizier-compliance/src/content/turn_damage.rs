use vizier_content_magic::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::{composed_spell, one_target, positive_i64_operand};

use super::permanent_type_operand;

const OPERATION: &str =
    "gain_life_then_damage_controller_creature_equal_to_controller_damage_this_turn";
const FILTERED_OPERATION: &str = "gain_life_equal_to_damage_by_permanent_type_this_turn";

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key == FILTERED_OPERATION {
        let [permanent_type, multiplier] = operation.operands.as_slice() else {
            return Err(ComplianceError::invalid(
                "filtered turn damage life gain requires a permanent type and multiplier",
            ));
        };
        return Ok(Some(composed_spell(
            Vec::new(),
            vec![EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn {
                permanent_type: permanent_type_operand(permanent_type)?,
                multiplier: positive_i64_operand(multiplier, "turn damage multiplier")?,
            }],
            None,
        )));
    }
    if operation.operation_key != OPERATION {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "turn-damage transfer does not take operands",
        ));
    }
    Ok(Some(composed_spell(
        vec![one_target(
            TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature]),
        )],
        vec![EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn],
        None,
    )))
}
