use vizier_content_magic::{
    AbilityAst, EffectSpec, SpellEffectSpec, TargetSpec, TargetSpecPredicate,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "forced_mana_transfer" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local forced-mana-transfer operation requires target player",
        ));
    }
    Ok(Some(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::Player,
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        effects: vec![EffectSpec::ForcedLandManaTransfer],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })))
}
