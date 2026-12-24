pub(super) fn characteristic_resolution(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = crate::compiler_controlled_creature_pump::lower(spec) {
        return Some(program);
    }
    if let Some(program) = attached_animation::resolution(spec) {
        return Some(program);
    }
    if crate::compiler_activated_aura_protection::is_chosen_color_grant(spec) {
        return Some(vizier_content_magic::chosen_color_protection::resolution());
    }
    if let Some(program) = attached_resolution::resolution(spec) {
        return Some(program);
    }
    if let Some(program) = target_group_pump::resolution(spec) {
        return Some(program);
    }
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
            value: BasePowerToughnessValue::TargetPowerPlus(amount),
            recipient: EffectRecipient::Source,
        }),
    ] = spec.effects.as_slice()
    {
        return Some(target_power::resolution(*amount, spec.duration.clone()?));
    }
    let grant_ability = spec.effects.iter().find_map(|effect| match effect {
        EffectSpec::GiveAbility {
            recipient,
            granted_ability_ordinal,
            ..
        } => Some((*recipient, *granted_ability_ordinal)),
        _ => None,
    });
    if spec
        .effects
        .iter()
        .filter(|effect| matches!(effect, EffectSpec::GiveAbility { .. }))
        .count()
        > 1
    {
        return None;
    }
    let duration = spec
        .duration
        .clone()
        .map(duration_kind)
        .or_else(|| grant_ability.map(|_| DurationKind::Permanent))?;
    let mut recipient = None;
    let mut card_type_changes = 0usize;
    let mut power_toughness_changes = 0usize;
    let mut counter_change = None;
    let mut fixed_power_toughness = None;
    let mut grant_ability_seen = None;
    let mut color_change = None;
    for (index, effect) in spec.effects.iter().enumerate() {
        let effect_recipient = match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(counter),
                amount: CounterChangeAmount::Fixed(amount),
                recipient: effect_recipient,
            }) if index == 0 && *effect_recipient == EffectRecipient::Target => {
                counter_change = Some((*counter, *amount));
                continue;
            }
            EffectSpec::ChangeCardTypes {
                recipient: effect_recipient,
                card_types,
                ..
            } if !card_types.is_empty() => {
                card_type_changes += 1;
                *effect_recipient
            }
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value:
                    BasePowerToughnessValue::Fixed {
                        power: NumberExpr::Constant(power),
                        toughness: Some(NumberExpr::Constant(toughness)),
                    },
                recipient: effect_recipient,
            }) => {
                power_toughness_changes += 1;
                fixed_power_toughness = Some((*power, *toughness));
                *effect_recipient
            }
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value: BasePowerToughnessValue::RecipientManaValue,
                recipient: effect_recipient,
            }) => {
                power_toughness_changes += 1;
                *effect_recipient
            }
            EffectSpec::GiveAbility {
                recipient: effect_recipient,
                granted_ability_ordinal,
                ..
            } => {
                grant_ability_seen = Some(*granted_ability_ordinal);
                *effect_recipient
            }
            EffectSpec::SetColor(color) => {
                color_change = Some(*color);
                continue;
            }
            _ => return None,
        };
        if recipient
            .replace(effect_recipient)
            .is_some_and(|value| value != effect_recipient)
        {
            return None;
        }
    }
    let recipient = recipient?;
    (card_type_changes <= 1
        && power_toughness_changes <= 1
        && (card_type_changes + power_toughness_changes > 0 || grant_ability_seen.is_some()))
    .then_some(())?;
    characteristic_program(
        recipient,
        duration,
        counter_change,
        fixed_power_toughness,
        color_change,
    )
}

pub(crate) fn characteristic_program(
    recipient: EffectRecipient,
    duration: DurationKind,
    counter_change: Option<(crate::CounterKind, i64)>,
    fixed_power_toughness: Option<(i64, i64)>,
    color_change: Option<crate::ManaColor>,
) -> Option<Program> {
    let recipient_value_type = match recipient {
        EffectRecipient::Source => ValueType::Object,
        EffectRecipient::Target | EffectRecipient::AttachedObject => ValueType::Target,
        _ => return None,
    };
    let subject = Register::new(0, recipient_value_type);
    let ability = Register::new(1, ValueType::Ability);
    let mut next_register = 2u16;
    let mut operations = Vec::new();
    let mut required_capabilities =
        BTreeSet::from([Capability::CoreAction(ActionKind::CreateContinuousEffect)]);
    if recipient == EffectRecipient::Target {
        operations.push(Operation::ValidateTarget {
            target: subject,
            target_spec: 1,
        });
        required_capabilities.insert(Capability::TargetValidation);
    }
    if let Some((counter, amount)) = counter_change {
        let counter_register = Register::new(next_register, ValueType::Int);
        next_register += 1;
        let amount_register = Register::new(next_register, ValueType::Int);
        next_register += 1;
        operations.extend([
            Operation::ConstInt {
                out: counter_register,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount_register,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CounterChange,
                inputs: vec![subject, counter_register, amount_register],
            },
        ]);
        required_capabilities.insert(Capability::CounterChangeProposal);
    }
    let mut captures = vec![recipient_capture(recipient)?];
    operations.push(Operation::Capture {
        capture_tag: TARGET_CAPTURE,
        value: subject,
    });
    capture_characteristic_values(
        fixed_power_toughness,
        color_change,
        &mut next_register,
        &mut operations,
        &mut captures,
    );
    let duration_register = Register::new(next_register, ValueType::Duration);
    operations.extend([
        Operation::ConstDuration {
            out: duration_register,
            value: duration,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![subject, ability],
        captures,
        required_capabilities,
        operations,
    })
}
