use vizier_content_magic::{
    AbilityAst, EffectSpec, MAXIMUM_BOUNDED_ITEMS, ManaCostExpr, ManaSymbol, NumberExpr,
    NumberVariable, SpellEffectSpec, TargetCountCostIncreaseSpec, TargetSpec, TargetSpecPredicate,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::{positive_u32_operand, rule_key_operand};

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "deal_damage_divided_evenly" {
        return Ok(None);
    }
    let [amount, cost] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local evenly divided damage requires chosen X and an extra-target cost",
        ));
    };
    if rule_key_operand(amount) != Some("chosen_x") {
        return Err(ComplianceError::unsupported(
            "local evenly divided damage supports chosen X only",
        ));
    }
    Ok(Some(AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 0,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            predicate: TargetSpecPredicate::Any,
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        target_count_cost_increase: Some(TargetCountCostIncreaseSpec {
            free_targets: 1,
            cost: ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(positive_u32_operand(
                    cost,
                    "local extra-target cost",
                )?)],
            },
        }),
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        effects: vec![EffectSpec::EvenlyDividedDamage {
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipients: vizier_content_magic::EvenlyDividedDamageRecipients::LegalTargets,
        }],
        duration: None,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
    })))
}
