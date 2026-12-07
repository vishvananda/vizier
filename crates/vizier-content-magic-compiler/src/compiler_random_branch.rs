use super::{
    ActionKind, BTreeSet, BranchRegisters, Capability, EffectDuration, EffectRecipient, EffectSpec,
    NumberExpr, NumberVariable, Operation, ProposalKind, Register, TokenSpec, ValueType, allocate,
};

pub(super) fn operations(
    effects: &[EffectSpec],
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
) -> Result<Vec<Operation>, String> {
    let mut operations = Vec::new();
    let mut source_target = None;
    for effect in effects {
        append_effect(
            effect,
            registers,
            next,
            capabilities,
            &mut operations,
            &mut source_target,
        )?;
    }
    Ok(operations)
}

fn append_effect(
    effect: &EffectSpec,
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
    source_target: &mut Option<Register>,
) -> Result<(), String> {
    match effect {
        EffectSpec::Pump {
            power,
            toughness,
            recipient: EffectRecipient::Target,
        } => append_target_pump(power, toughness, registers, next, capabilities, operations),
        EffectSpec::CreateToken { count, token } => {
            append_token(count, token, registers, next, capabilities, operations)
        }
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::AbilityController,
        }) => {
            append_controller_damage(
                *amount,
                registers.controller,
                next,
                capabilities,
                operations,
            );
            Ok(())
        }
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::Star),
            recipient,
        }) => append_dynamic_damage(*recipient, registers, next, capabilities, operations),
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(count),
            recipient: EffectRecipient::AbilityController,
        }) => {
            append_controller_draw(*count, registers.controller, next, capabilities, operations);
            Ok(())
        }
        EffectSpec::PlayerLosesGame { .. } => {
            operations.extend(super::loss_operations(
                effect,
                registers,
                next,
                capabilities,
            )?);
            Ok(())
        }
        EffectSpec::CounterTarget(crate::EffectRecipient::Target) => {
            append_counter_target(registers, capabilities, operations)
        }
        EffectSpec::ChangeCombatMembership { kind, selection } => {
            append_combat_membership(*kind, selection, registers, next, capabilities, operations)
        }
        EffectSpec::SetTapped {
            tapped,
            recipient: EffectRecipient::Source,
        } => {
            append_source_tapped(
                *tapped,
                registers.source,
                next,
                capabilities,
                operations,
                source_target,
            );
            Ok(())
        }
        EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::CantBlock,
            recipient: EffectRecipient::Source,
            duration,
        } => append_source_cant_block(
            duration,
            registers.source,
            next,
            capabilities,
            operations,
            source_target,
        ),
        _ => Err("unsupported random branch effect".to_owned()),
    }
}

fn append_target_pump(
    power: &NumberExpr,
    toughness: &NumberExpr,
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) -> Result<(), String> {
    let [target] = registers.targets.as_slice() else {
        return Err("random pump branch needs one target".to_owned());
    };
    let ability = registers
        .ability
        .ok_or_else(|| "random pump branch needs an ability parameter".to_owned())?;
    let NumberExpr::Constant(power) = power else {
        return Err("random pump values must be constant".to_owned());
    };
    let NumberExpr::Constant(toughness) = toughness else {
        return Err("random pump values must be constant".to_owned());
    };
    let power_register = allocate(next, ValueType::Int);
    let toughness_register = allocate(next, ValueType::Int);
    let duration_register = allocate(next, ValueType::Duration);
    operations.extend([
        Operation::ValidateTarget {
            target: *target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: power_register,
            value: *power,
        },
        Operation::ConstInt {
            out: toughness_register,
            value: *toughness,
        },
        Operation::Capture {
            capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
            value: *target,
        },
        Operation::Capture {
            capture_tag: crate::compiler_continuous_effect::POWER_CAPTURE,
            value: power_register,
        },
        Operation::Capture {
            capture_tag: crate::compiler_continuous_effect::TOUGHNESS_CAPTURE,
            value: toughness_register,
        },
        Operation::ConstDuration {
            out: duration_register,
            value: vizier_rules::DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    capabilities.extend([
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::CreateContinuousEffect),
    ]);
    Ok(())
}

fn append_token(
    count: &crate::ResolutionNumberExpression,
    token: &TokenSpec,
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) -> Result<(), String> {
    let definition = registers
        .token_definitions
        .iter()
        .find_map(|(candidate, definition)| (*candidate == token).then_some(*definition))
        .expect("random branch token definition");
    let crate::ResolutionNumberExpression::Constant(count) = count else {
        return Err("random token count must be constant".to_owned());
    };
    let count_register = allocate(next, ValueType::Int);
    operations.extend([
        Operation::ConstInt {
            out: count_register,
            value: *count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: vec![definition, registers.controller, count_register],
        },
    ]);
    capabilities.insert(Capability::CreateTokenProposal);
    Ok(())
}

fn append_controller_damage(
    amount: i64,
    controller: Register,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) {
    let amount_register = allocate(next, ValueType::Int);
    operations.extend([
        Operation::ConstInt {
            out: amount_register,
            value: amount,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![controller, amount_register],
        },
    ]);
    capabilities.insert(Capability::DamageProposal);
}

fn append_dynamic_damage(
    recipient: EffectRecipient,
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) -> Result<(), String> {
    let count_target_controller = match recipient {
        EffectRecipient::Target => false,
        EffectRecipient::AbilityController => true,
        _ => return Err("unsupported random dynamic damage recipient".to_owned()),
    };
    operations.extend(super::dynamic_damage_operations(
        count_target_controller,
        recipient,
        registers.controller,
        &registers.targets,
        next,
        capabilities,
    )?);
    Ok(())
}

fn append_controller_draw(
    count: i64,
    controller: Register,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) {
    let count_register = allocate(next, ValueType::Int);
    operations.extend([
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![controller, count_register],
        },
    ]);
    capabilities.insert(Capability::DrawProposal);
}

fn append_counter_target(
    registers: &BranchRegisters<'_>,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) -> Result<(), String> {
    let [target] = registers.targets.as_slice() else {
        return Err("random counter branch needs one target".to_owned());
    };
    operations.extend([
        Operation::ValidateTarget {
            target: *target,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            inputs: vec![*target],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    capabilities.extend([
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::CounterStackObject),
    ]);
    Ok(())
}

fn append_combat_membership(
    kind: vizier_rules::CombatMembershipKind,
    selection: &crate::ObjectSetSelection,
    registers: &BranchRegisters<'_>,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
) -> Result<(), String> {
    let (objects, bound) = match selection {
        crate::ObjectSetSelection::Single(EffectRecipient::Source) => {
            let objects = allocate(next, ValueType::ObjectSet);
            operations.push(Operation::AsObjectSet {
                out: objects,
                input: registers.source,
            });
            (objects, 1)
        }
        crate::ObjectSetSelection::Related(selector) => {
            let objects = crate::compiler_object_set::select_related_objects(
                selector,
                registers.source,
                next,
                operations,
            )
            .ok_or_else(|| "unsupported related-object selection".to_owned())?;
            capabilities.insert(Capability::CandidateSelection);
            (objects, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        }
        crate::ObjectSetSelection::Single(_) => {
            return Err("unsupported scalar object selection".to_owned());
        }
    };
    let change = allocate(next, ValueType::CombatMembership);
    operations.extend([
        Operation::ConstCombatMembership {
            out: change,
            value: kind,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChangeCombatMembership,
            inputs: vec![change, objects],
            continuation_slot: None,
            item_bound: bound,
        },
    ]);
    capabilities.insert(Capability::CoreAction(ActionKind::ChangeCombatMembership));
    Ok(())
}

fn ensure_source_target(
    source: Register,
    next: &mut u16,
    operations: &mut Vec<Operation>,
    source_target: &mut Option<Register>,
) -> Register {
    *source_target.get_or_insert_with(|| {
        let target = allocate(next, ValueType::Target);
        operations.push(Operation::AsTarget {
            out: target,
            input: source,
        });
        target
    })
}

fn append_source_tapped(
    tapped: bool,
    source: Register,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
    source_target: &mut Option<Register>,
) {
    let target = ensure_source_target(source, next, operations, source_target);
    let tapped_register = allocate(next, ValueType::Bool);
    operations.extend([
        Operation::ConstBool {
            out: tapped_register,
            value: tapped,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: vec![target, tapped_register],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    capabilities.insert(Capability::CoreAction(ActionKind::SetObjectTapped));
}

fn append_source_cant_block(
    duration: &EffectDuration,
    source: Register,
    next: &mut u16,
    capabilities: &mut BTreeSet<Capability>,
    operations: &mut Vec<Operation>,
    source_target: &mut Option<Register>,
) -> Result<(), String> {
    let target = ensure_source_target(source, next, operations, source_target);
    let duration_register = allocate(next, ValueType::Duration);
    let rule_register = allocate(next, ValueType::CapturedRule);
    let rule_effect = crate::compiler_rule_effect::lower(
        vizier_rules::CapturedRuleKind::CantBlock,
        target,
        duration_register,
        rule_register,
        crate::compiler_continuous_effect::duration_kind(duration.clone()),
    )
    .ok_or_else(|| "invalid captured-rule subject".to_owned())?;
    operations.extend(rule_effect.operations);
    capabilities.insert(rule_effect.capability);
    Ok(())
}
