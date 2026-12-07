use super::{
    ComplianceError, EffectSpec, SourceTapCondition, StructuredAbility, TriggerControllerScope,
    TriggerEffect, TriggerPlayer, TriggerStep, ability_ordinal, fixed_mana_cost,
    positive_i64_operand, proto, step_trigger_ast, step_trigger_with_payment_ast,
    step_trigger_with_resolution_ast,
};

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if let Some(ability) = super::cumulative_upkeep::structured(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = super::player_life::upkeep(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = super::extremal_destruction::upkeep(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = super::direct_upkeep_trigger(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = super::upkeep_sacrifice_conditional_subtype(index, operation)? {
        return Ok(Some(ability));
    }
    if let Some(ability) = mana_vault_trigger(index, operation)? {
        return Ok(Some(ability));
    }
    upkeep_controller_payment(index, operation)
}

fn mana_vault_trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = if operation.operation_key == "upkeep_controller_may_pay_untap_source" {
        step_trigger_with_payment_ast(
            TriggerControllerScope::SourceController,
            TriggerPlayer::AbilityController,
            fixed_mana_cost(&operation.operands)?,
            EffectSpec::SetTapped {
                tapped: false,
                recipient: vizier_content_magic::EffectRecipient::Source,
            },
        )
    } else if let ("draw_step_source_controller_tapped_damage", [amount]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        step_trigger_ast(
            TriggerStep::Draw,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Tapped,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: positive_i64_operand(amount, "local trigger damage amount")?,
                },
            },
        )
    } else {
        return Ok(None);
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}

fn upkeep_controller_payment(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let (cost, effect) = match operation.operation_key.as_str() {
        "upkeep_controller_pay_or_sacrifice_source" => (
            operation.operands.as_slice(),
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
        "upkeep_controller_pay_or_damage" => {
            let Some((amount, cost)) = operation.operands.split_first() else {
                return Err(ComplianceError::invalid(
                    "local upkeep damage payment requires damage and mana operands",
                ));
            };
            (
                cost,
                EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::AbilityController,
                        amount: positive_i64_operand(amount, "local unpaid damage amount")?,
                    },
                },
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            Some(vizier_content_magic::ResolutionPaymentSpec {
                cost: vizier_content_magic::ResolutionPaymentCostSpec::Fixed(fixed_mana_cost(
                    cost,
                )?),
                payer: TriggerPlayer::AbilityController,
                effect_on: vizier_content_magic::ResolutionPaymentOutcome::Declined,
                repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            }),
            None,
            effect,
        ),
    }))
}
