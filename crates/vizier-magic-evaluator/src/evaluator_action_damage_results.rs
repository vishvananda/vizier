fn evaluate_damage_result_life_gain(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, result, target] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
        ));
    };
    let player = player_value(registers, player.index)?;
    let target = target_value(registers, target.index)?.clone();
    match require(registers, result.index, ValueType::DamageResult)? {
        RuntimeValue::DamageResult(result) => effects.push(
            ProgramEffect::GainLifeEqualToDamageDealtBoundedByRecipient {
                player,
                result: *result,
                target,
            },
        ),
        RuntimeValue::ResolvedDamage(result) => effects.push(
            ProgramEffect::GainLifeFromResolvedDamageBoundedByRecipient {
                player,
                result: result.clone(),
            },
        ),
        _ => unreachable!("require checked the damage-result value type"),
    }
    Ok(())
}

fn evaluate_damage_result_tap(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [object, result, target, tapped] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::SetObjectTappedIfDamageDealtToTarget,
        ));
    };
    let object = object_value(registers, object.index)?.clone();
    let target = target_value(registers, target.index)?.clone();
    let tapped = bool_value(registers, tapped.index)?;
    match require(registers, result.index, ValueType::DamageResult)? {
        RuntimeValue::DamageResult(result) => {
            effects.push(ProgramEffect::SetObjectTappedIfDamageDealtToTarget {
                object,
                result: *result,
                target,
                tapped,
            });
        }
        RuntimeValue::ResolvedDamage(result) => {
            if result
                .recipients
                .iter()
                .any(|recipient| recipient.target == target && recipient.amount > 0)
                && let ObjectReference::Live(object) = object
            {
                effects.push(ProgramEffect::CoreAction(
                    CoreActionEffect::SetObjectTapped {
                        target: TargetRef::Object(object),
                        tapped,
                    },
                ));
            }
        }
        _ => unreachable!("require checked the damage-result value type"),
    }
    Ok(())
}
