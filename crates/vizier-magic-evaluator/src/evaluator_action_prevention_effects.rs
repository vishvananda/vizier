fn evaluate_prevention(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    match (kind, inputs) {
        (ActionKind::CreatePreventionShield, _) => {
            return prevention::evaluate_shield(inputs, registers, effects);
        }
        (ActionKind::CreateObjectCombatDamagePrevention, [_, _, _, _, _]) => {
            return prevention::evaluate_source_combat_payment(inputs, registers, effects);
        }
        (
            ActionKind::PreventionShieldWithCounterRider,
            [target, amount, counter_kind, per, ability],
        ) => {
            let per = int_value(registers, per.index)?;
            if per <= 0 {
                return Err(EvaluationError::InvalidActionCount(per));
            }
            effects.push(ProgramEffect::PreventionShieldWithCounterRider {
                target: target_value(registers, target.index)?.clone(),
                amount: int_value(registers, amount.index)?,
                counter_kind: int_value(registers, counter_kind.index)?,
                ability: ability_value(registers, ability.index)?,
            });
        }
        (ActionKind::SpecialDamagePrevention, [mode]) => match int_value(registers, mode.index)? {
            vizier_rules::SPECIAL_PREVENTION_CHOSEN_SOURCE_HALF => {
                effects.push(ProgramEffect::ChosenSourceDamageHalfPrevention);
            }
            vizier_rules::SPECIAL_PREVENTION_FLYING_CREATURES => {
                effects.push(ProgramEffect::PreventControllerDamageFromFlyingCreatures);
            }
            mode => return Err(EvaluationError::InvalidActionCount(mode)),
        },
        (ActionKind::InstallObjectDamagePrevention, [target]) => {
            effects.push(ProgramEffect::CreateObjectDamagePrevention {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        (ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention, [player]) => {
            effects.push(
                ProgramEffect::PreventPlayerDamageFromAttackingCreaturesWithoutFlying {
                    player: player_value(registers, player.index)?,
                },
            );
        }
        (ActionKind::CreateCombatDamagePrevention, []) => effects.push(ProgramEffect::CombatShield),
        (
            ActionKind::CreateDamageEffect,
            [
                damage,
                change,
                value,
                players,
                budget,
                next_time,
                rider,
                duration,
                source,
                recipient,
                destination,
                operands @ ..,
            ],
        ) => {
            let mut operands = operands.iter();
            let source = damage_side(registers, *source, &mut operands, kind)?;
            let recipient = damage_side(registers, *recipient, &mut operands, kind)?;
            let destination = damage_side(registers, *destination, &mut operands, kind)?;
            if operands.next().is_some() {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            let change = int_value(registers, change.index)?;
            let rider = prevention_value(registers, *rider, PreventionRider::from_tag)?;
            let mut rider_target = None;
            let outcome = if change == vizier_rules::REDIRECT_DAMAGE_CHANGE {
                match destination {
                    SideOperand::Bound(destination) => DamageOutcome::Redirect(destination),
                    SideOperand::SourceController => DamageOutcome::RedirectToSourceController,
                    SideOperand::Any
                    | SideOperand::Described(_)
                    | SideOperand::DescribedKeeping { .. }
                    | SideOperand::Chosen { .. } => {
                        return Err(EvaluationError::UnsupportedAction(kind));
                    }
                }
            } else {
                let value = int_value(registers, value.index)?;
                // Only an event body names a target of its own.
                if rider == PreventionRider::Body
                    && let SideOperand::Bound(target) = &destination
                {
                    rider_target = Some(target.clone());
                }
                DamageOutcome::Change(
                    u8::try_from(change)
                        .ok()
                        .zip(u32::try_from(value).ok())
                        .and_then(|(change, value)| DamageChange::from_tags(change, value))
                        .ok_or(EvaluationError::InvalidActionCount(change))?,
                )
            };
            effects.push(ProgramEffect::CreateDamageEffect(DamageEffectRequest {
                damage: prevention_value(registers, *damage, PreventedDamage::from_tag)?,
                outcome,
                players: prevention_value(registers, *players, ProtectedPlayers::from_tag)?,
                source,
                recipient,
                budget: int_value(registers, budget.index)?,
                next_time: bool_value(registers, next_time.index)?,
                rider,
                rider_target,
                duration: duration_value(registers, duration.index)?,
            }));
        }
        (
            kind @ (ActionKind::CreateObjectCombatDamagePrevention
            | ActionKind::MayCreateObjectCombatDamagePrevention),
            [target],
        ) => {
            let target = target_value(registers, target.index)?.clone();
            // The marker capture narrows the mandatory shield to damage dealt
            // by the target; optional prevention retains its own action kind.
            if kind == ActionKind::CreateObjectCombatDamagePrevention
                && matches!(
                    captures.get(&vizier_rules::SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE),
                    Some(RuntimeValue::Bool(true))
                )
            {
                effects.push(ProgramEffect::CreateSourceCombatDamagePrevention { target });
            } else {
                effects.push(ProgramEffect::CreateObjectCombatDamagePrevention { target });
            }
        }
        (ActionKind::CreateDamageRedirectionToPlayer, [target, player, amount]) => {
            let amount = int_value(registers, amount.index)?;
            if amount <= 0 {
                return Err(EvaluationError::InvalidActionCount(amount));
            }
            effects.push(ProgramEffect::CreateDamageRedirectionToPlayer {
                target: target_value(registers, target.index)?.clone(),
                player: player_value(registers, player.index)?,
                amount,
            });
        }
        (ActionKind::ShieldObjectFromChosenSource, [target]) => {
            effects.push(ProgramEffect::CreateChosenSourceObjectPreventionShield {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        (ActionKind::CreateChosenSourceDamagePrevention, [filter_kind, filter_mask, gain_life]) => {
            let filter_kind_value = int_value(registers, filter_kind.index)?;
            let filter_mask_value = int_value(registers, filter_mask.index)?;
            let filter_kind = ChosenSourceFilterKind::from_runtime_tag(filter_kind_value)
                .ok_or(EvaluationError::InvalidActionCount(filter_kind_value))?;
            let gain_life = bool_value(registers, gain_life.index)?;
            match (filter_kind, filter_mask_value, gain_life) {
                (ChosenSourceFilterKind::Any, 0, true) => {
                    effects.push(ProgramEffect::CreateChosenSourcePreventionAndLifeShield);
                }
                (ChosenSourceFilterKind::Any, 0, false) => {
                    effects.push(ProgramEffect::CreateChosenSourcePreventionShield {
                        filter: ChosenSourceFilter::Any,
                    });
                }
                (ChosenSourceFilterKind::Color, color_mask, false) => {
                    let color_mask = u8::try_from(color_mask)
                        .ok()
                        .filter(|mask| *mask != 0 && ColorSet::from_bits(*mask).is_ok())
                        .ok_or(EvaluationError::InvalidColorMask(color_mask))?;
                    effects.push(ProgramEffect::CreateChosenSourcePreventionShield {
                        filter: ChosenSourceFilter::Color(color_mask),
                    });
                }
                (ChosenSourceFilterKind::PermanentType, permanent_type_mask, false) => {
                    let permanent_type_mask = u8::try_from(permanent_type_mask)
                        .ok()
                        .filter(|mask| {
                            *mask != 0
                                && *mask
                                    & !vizier_content_magic::PermanentType::ALL
                                        .into_iter()
                                        .fold(0, |known, value| known | value.runtime_bit())
                                    == 0
                        })
                        .ok_or(EvaluationError::InvalidPermanentTypeMask(
                            permanent_type_mask,
                        ))?;
                    effects.push(ProgramEffect::CreateChosenSourcePreventionShield {
                        filter: ChosenSourceFilter::PermanentTypes(permanent_type_mask),
                    });
                }
                (ChosenSourceFilterKind::Source, 0, false) => {
                    effects.push(ProgramEffect::CreateSourceDamagePreventionShield);
                }
                (ChosenSourceFilterKind::Color | ChosenSourceFilterKind::Any, invalid_mask, _) => {
                    return Err(EvaluationError::InvalidColorMask(invalid_mask));
                }
                (ChosenSourceFilterKind::PermanentType, invalid_mask, _) => {
                    return Err(EvaluationError::InvalidPermanentTypeMask(invalid_mask));
                }
                (
                    ChosenSourceFilterKind::Source | ChosenSourceFilterKind::ChosenColor,
                    invalid_mask,
                    _,
                ) => {
                    return Err(EvaluationError::InvalidActionCount(invalid_mask));
                }
            }
        }
        (ActionKind::CreateChosenSourceDamageRedirection, [target]) => {
            effects.push(ProgramEffect::CreateChosenSourceDamageRedirection {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        (ActionKind::PreventChosenSourceDamageToTarget, [target]) => {
            let TargetRef::Object(target) = target_value(registers, target.index)? else {
                return Err(EvaluationError::UnsupportedAction(kind));
            };
            effects.push(ProgramEffect::PreventChosenSourceDamageToTarget {
                target: TargetRef::Object(*target),
            });
        }
        (ActionKind::RedirectAttachedDamageToTarget, [target]) => {
            effects.push(ProgramEffect::RedirectAttachedDamageToTarget {
                target: target_value(registers, target.index)?.clone(),
            });
        }
        (ActionKind::ChooseDamageSource, [filter_kind, filter_mask]) => {
            let filter = ChosenSourceFilter::from_operands(
                int_value(registers, filter_kind.index)?,
                int_value(registers, filter_mask.index)?,
            )
            .ok_or(EvaluationError::UnsupportedAction(kind))?;
            effects.push(ProgramEffect::ChooseDamageSource { filter });
        }
        (ActionKind::CreateChosenSourceDamageReflection, []) => {
            effects.push(ProgramEffect::CreateChosenSourceDamageReflection);
        }
        (ActionKind::CreateUnblockedCombatDamagePrevention, [unprevented]) => {
            let unprevented = int_value(registers, unprevented.index)?;
            if unprevented < 0 {
                return Err(EvaluationError::InvalidActionCount(unprevented));
            }
            effects
                .push(ProgramEffect::CreateChosenUnblockedCombatPreventionShield { unprevented });
        }
        (kind, _) => return Err(EvaluationError::UnsupportedAction(kind)),
    }
    Ok(())
}

/// One side of a damage effect: its form, then the operand that it names.
fn damage_side(
    registers: &RegisterFile,
    form: Register,
    operands: &mut std::slice::Iter<'_, Register>,
    kind: ActionKind,
) -> Result<SideOperand, EvaluationError> {
    let form = prevention_value(registers, form, DamageSideForm::from_tag)?;
    let mut operand = || {
        operands
            .next()
            .ok_or(EvaluationError::UnsupportedAction(kind))
    };
    Ok(match form {
        DamageSideForm::Any => SideOperand::Any,
        DamageSideForm::Bound => {
            SideOperand::Bound(target_value(registers, operand()?.index)?.clone())
        }
        DamageSideForm::Described => SideOperand::Described(operand()?.index),
        DamageSideForm::Chosen => {
            let chosen = operand()?.index;
            let filter_kind = int_value(registers, operand()?.index)?;
            let filter_mask = int_value(registers, operand()?.index)?;
            let chosen = match object_set_value(registers, chosen)? {
                [] => None,
                [source] => Some(source.clone()),
                [_, _, ..] => return Err(EvaluationError::UnsupportedAction(kind)),
            };
            SideOperand::Chosen {
                source: chosen,
                filter: ChosenSourceFilter::from_operands(filter_kind, filter_mask)
                    .ok_or(EvaluationError::UnsupportedAction(kind))?,
            }
        }
        DamageSideForm::SourceController => SideOperand::SourceController,
        DamageSideForm::DescribedKeeping => {
            let set = operand()?.index;
            let kept = operand()?;
            let value = if kept.value_type == ValueType::Player {
                crate::state::TypedValue::Player(player_value(registers, kept.index)?)
            } else if kept.value_type == ValueType::Object {
                let RuntimeValue::Object(object) =
                    super::require(registers, kept.index, ValueType::Object)?
                else {
                    return Err(EvaluationError::UnsupportedAction(kind));
                };
                crate::state::TypedValue::Object(object.clone())
            } else {
                let RuntimeValue::Color(color) =
                    super::require(registers, kept.index, ValueType::Color)?
                else {
                    return Err(EvaluationError::UnsupportedAction(kind));
                };
                crate::state::TypedValue::Color(*color)
            };
            SideOperand::DescribedKeeping {
                set,
                register: kept.index,
                value,
            }
        }
    })
}

/// An operand that names one value of a prevention effect.
fn prevention_value<T>(
    registers: &RegisterFile,
    register: Register,
    decode: impl Fn(i64) -> Option<T>,
) -> Result<T, EvaluationError> {
    let tag = int_value(registers, register.index)?;
    decode(tag).ok_or(EvaluationError::InvalidActionCount(tag))
}

/// Whether the one illegal operand of a created damage effect is the target
/// that only its event body names. The effect then starts without that
/// target, because the rest of the spell still resolves (rule 608.2b).
pub(super) fn lost_rider_target(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    state: &super::EvaluationState,
) -> Result<bool, EvaluationError> {
    const CHANGE: usize = 1;
    const RIDER: usize = 6;
    const DESTINATION: usize = 10;
    let invalid = |register: &Register| state.invalid_registers.contains(&register.index);
    // The operand of a bound destination is the last input.
    let Some((last, others)) = inputs.split_last() else {
        return Ok(false);
    };
    if kind != ActionKind::CreateDamageEffect
        || !invalid(last)
        || others.iter().any(invalid)
        || others.len() <= DESTINATION
    {
        return Ok(false);
    }
    Ok(matches!(
        prevention_value(registers, inputs[DESTINATION], DamageSideForm::from_tag)?,
        DamageSideForm::Bound
    ) && int_value(registers, inputs[CHANGE].index)? != vizier_rules::REDIRECT_DAMAGE_CHANGE
        && prevention_value(registers, inputs[RIDER], PreventionRider::from_tag)?
            == PreventionRider::Body)
}
