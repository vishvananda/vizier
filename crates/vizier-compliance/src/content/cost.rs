use vizier_content_magic::{
    AbilityAst, AdditionalCostSpec, EffectSpec, ManaValueOutput, PermanentType, SpellEffectSpec,
    TargetSpecPredicate,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::mana_kind_operand;
use crate::ComplianceError;

pub(super) fn structured_sacrifice_for_mana(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key == "sacrifice_creature_for_mana_combination" {
        return structured_sacrifice_for_mana_combination(operation).map(Some);
    }
    if operation.operation_key != "sacrifice_creature_for_mana_value" {
        return Ok(None);
    }
    let [kind] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local sacrifice-for-mana operation requires one mana kind",
        ));
    };
    Ok(Some(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: vec![AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        targets: Vec::new(),
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects: vec![EffectSpec::AddControllerManaFromObjectManaValue {
            output: ManaValueOutput::Fixed(mana_kind_operand(kind)?),
            object_index: 0,
            additional: 0,
            spend_restrictions: Vec::new(),
        }],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })))
}

/// The spender divides the sacrificed creature's mana value between the two
/// named colors as the spell resolves.
fn structured_sacrifice_for_mana_combination(
    operation: &proto::TypedOperation,
) -> Result<AbilityAst, ComplianceError> {
    let [first, second] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local combination mana operation requires two mana kinds",
        ));
    };
    Ok(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: vec![AdditionalCostSpec::Sacrifice(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        targets: Vec::new(),
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects: vec![EffectSpec::AddControllerManaFromObjectManaValue {
            output: ManaValueOutput::Combination([
                mana_kind_operand(first)?,
                mana_kind_operand(second)?,
            ]),
            object_index: 0,
            additional: 0,
            spend_restrictions: Vec::new(),
        }],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    }))
}
