use vizier_content_magic::{
    EffectSpec, ManaCostExpr, PermanentType, StructuredAbility, TargetSpecPredicate,
};

use super::{ComplianceError, ability_ordinal, proto, rule_key_operand};
use crate::content_support::{composed_activated, composed_activation, one_target};

pub(super) fn activated(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "set_basic_land_type_until_source_leaves" {
        return Ok(None);
    }
    let [target, land, land_type] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "source-bounded basic-land type requires a target land and subtype",
        ));
    };
    if rule_key_operand(target) != Some("target") || rule_key_operand(land) != Some("land") {
        return Err(ComplianceError::invalid(
            "source-bounded basic-land type requires a target land",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: composed_activated(
            composed_activation(mana_cost, ability.taps_source),
            vec![one_target(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Land,
            ]))],
            vec![EffectSpec::SetBasicLandTypeUntilSourceLeaves {
                land_type: super::basic_land::operand(land_type)?,
                until_controller_untap: false,
                duration: None,
            }],
            None,
        ),
    }))
}
