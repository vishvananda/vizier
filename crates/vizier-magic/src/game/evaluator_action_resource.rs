use super::{
    ActionKind, CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile,
    RuntimeValue, ValueType, int_value, mana_kind, player_value, positive_mana_amount, require,
};

pub(super) fn evaluate_resource_action(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let (player, resource, amount, validation, expiry) = match inputs {
        [player, resource, amount]
            if matches!(
                kind,
                ActionKind::AddResource
                    | ActionKind::ProducePhaseMana
                    | ActionKind::ProduceColoredMana
            ) =>
        {
            (
                *player,
                *resource,
                *amount,
                vizier_rules::RESOURCE_VALIDATION_NONE,
                None,
            )
        }
        [player, resource, amount, lifetime]
            if matches!(
                kind,
                ActionKind::AddResource | ActionKind::ProduceColoredMana
            ) =>
        {
            (
                *player,
                *resource,
                *amount,
                vizier_rules::RESOURCE_VALIDATION_NONE,
                Some(*lifetime),
            )
        }
        [player, resource, amount, validation] if kind == ActionKind::AddValidatedResource => (
            *player,
            *resource,
            *amount,
            int_value(registers, validation.index)?,
            None,
        ),
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    let player = player_value(registers, player.index)?;
    let resource = if kind == ActionKind::ProduceColoredMana {
        let RuntimeValue::Color(color) = require(registers, resource.index, ValueType::Color)?
        else {
            return Err(EvaluationError::UnsupportedAction(kind));
        };
        mana_kind(*color as i64)?
    } else {
        mana_kind(int_value(registers, resource.index)?)?
    };
    let expires = if let Some(expiry) = expiry {
        let tag = int_value(registers, expiry.index)?;
        match vizier_rules::ResourceLifetime::from_tag(tag)
            .ok_or(EvaluationError::InvalidActionCount(tag))?
        {
            vizier_rules::ResourceLifetime::Step => crate::state::ManaExpiry::Step,
            vizier_rules::ResourceLifetime::Phase => crate::state::ManaExpiry::Phase,
            vizier_rules::ResourceLifetime::Turn => crate::state::ManaExpiry::Turn,
        }
    } else if kind == ActionKind::ProducePhaseMana {
        crate::state::ManaExpiry::Phase
    } else {
        crate::state::ManaExpiry::Step
    };
    let amount = int_value(registers, amount.index)?;
    if amount == 0 || ((kind == ActionKind::ProducePhaseMana || expiry.is_some()) && amount < 0) {
        return Ok(());
    }
    let effect = if validation == vizier_rules::RESOURCE_VALIDATION_NONE
        || validation == vizier_rules::RESOURCE_VALIDATION_COMBINATION
    {
        CoreActionEffect::AddResource {
            player,
            kind: resource,
            amount: positive_mana_amount(amount)?,
            expires,
        }
    } else if let Some(scope) = vizier_rules::LandManaScope::from_operand(validation) {
        CoreActionEffect::LandQualifiedResource {
            player,
            kind: resource,
            amount: positive_mana_amount(amount)?,
            scope,
        }
    } else {
        return Err(EvaluationError::InvalidActionCount(validation));
    };
    effects.push(ProgramEffect::CoreAction(effect));
    Ok(())
}
