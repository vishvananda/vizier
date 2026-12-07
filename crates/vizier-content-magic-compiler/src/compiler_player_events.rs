//! Ordered player proposals built from independent effects.

use crate::ability_spec::{ObjectCount, ObjectCountAmount, ObjectCountConsumer};
use crate::compiler_object_count as object_count;
use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer,
};
use std::collections::BTreeSet;
use vizier_content_text::{IntegerOperand, draw_operations, life_change_operations};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[derive(Clone, Copy)]
enum Event<'a> {
    Draw(&'a NumberExpr),
    Counted(&'a ObjectCountAmount, &'a ObjectCountConsumer),
    FixedDraw(i64),
    GainLife(i64),
    LoseLife(i64),
    AddMana(crate::ManaColor, ManaMeasure),
}

#[derive(Clone, Copy)]
enum ManaMeasure {
    Constant(u32),
    SourceCounters(crate::CounterKind),
}

impl<'a> Event<'a> {
    fn lower(effect: &'a EffectSpec) -> Option<(Self, EffectRecipient)> {
        match effect {
            EffectSpec::CountedObjects { amount, consumer } => {
                let recipient = match consumer {
                    ObjectCountConsumer::Draw
                    | ObjectCountConsumer::GainLife { to_target: false } => {
                        EffectRecipient::AbilityController
                    }
                    ObjectCountConsumer::GainLife { to_target: true } => EffectRecipient::Target,
                    ObjectCountConsumer::DamageTarget
                    | ObjectCountConsumer::MillTarget
                    | ObjectCountConsumer::CreateTokens { .. }
                    | ObjectCountConsumer::ModifyPowerToughness { .. } => return None,
                };
                Some((Self::Counted(amount, consumer), recipient))
            }
            EffectSpec::Primitive(EffectPrimitive::Draw { count, recipient }) => {
                let event = match count {
                    NumberExpr::Constant(value) => Self::FixedDraw(*value),
                    number => Self::Draw(number),
                };
                Some((event, *recipient))
            }
            EffectSpec::Primitive(EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(amount),
                recipient,
            }) if *amount >= 0 => Some((Self::GainLife(*amount), *recipient)),
            EffectSpec::LoseLife {
                amount: NumberExpr::Constant(amount),
                recipient,
            } if *amount >= 0 => Some((Self::LoseLife(*amount), *recipient)),
            _ => None,
        }
    }

    fn fixed(self) -> bool {
        match self {
            Self::FixedDraw(count) => count >= 0,
            Self::Draw(_) | Self::Counted(..) | Self::AddMana(..) => false,
            Self::GainLife(_) | Self::LoseLife(_) => true,
        }
    }

    fn append(self, program: &mut Program, player: Register, amount: Register) -> Option<()> {
        let capability = match self {
            Self::FixedDraw(count) if count >= 0 => {
                program.operations.extend(draw_operations(
                    player,
                    amount,
                    IntegerOperand::Constant(count),
                ));
                Capability::DrawProposal
            }
            Self::Draw(_) | Self::FixedDraw(_) | Self::Counted(..) => return None,
            Self::GainLife(life) | Self::LoseLife(life) => {
                let delta = if matches!(self, Self::LoseLife(_)) {
                    -life
                } else {
                    life
                };
                program.operations.extend(life_change_operations(
                    player,
                    amount,
                    IntegerOperand::Constant(delta),
                ));
                Capability::LifeChangeProposal
            }
            Self::AddMana(color, ManaMeasure::Constant(count)) => {
                let kind = Register::new(amount.index.checked_add(1)?, ValueType::Int);
                program.operations.extend([
                    Operation::ConstInt {
                        out: kind,
                        value: color as i64,
                    },
                    Operation::ConstInt {
                        out: amount,
                        value: i64::from(count),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        inputs: vec![player, kind, amount],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ]);
                Capability::CoreAction(ActionKind::AddResource)
            }
            Self::AddMana(color, ManaMeasure::SourceCounters(counter)) => {
                let kind = Register::new(amount.index.checked_add(1)?, ValueType::Int);
                let resource = Register::new(amount.index.checked_add(2)?, ValueType::Int);
                program.required_capabilities.insert(Capability::StateQuery);
                program
                    .operations
                    .extend(crate::compiler_mana::source_counter_amount(
                        counter, kind, amount, None,
                    ));
                program
                    .operations
                    .extend(crate::compiler_mana::add_measured_resource(
                        color, player, resource, amount,
                    ));
                Capability::CoreAction(ActionKind::AddResource)
            }
        };
        program.required_capabilities.insert(capability);
        Some(())
    }
}

/// Use one retained player parameter for each role used by the step program.
pub(super) fn lower_step(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || spec.effects.is_empty()
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
    {
        return None;
    }
    if let [
        EffectSpec::TriggerPlayerDraw { player, .. }
        | EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::GainLife { player, .. }
                | TriggerEffect::LoseLife { player, .. }
                | TriggerEffect::AddMana { player, .. },
        },
    ] = spec.effects.as_slice()
        && (*player == TriggerPlayer::ActivePlayer
            || trigger.controller_scope == TriggerControllerScope::SourceController)
    {
        // The normal single effect already receives the observed player.
        return None;
    }
    if let [EffectSpec::LoseLife { recipient, .. }] = spec.effects.as_slice()
        && (*recipient == EffectRecipient::AllPlayers
            || (*recipient == EffectRecipient::OpponentsOfAbilityController
                && trigger.controller_scope == TriggerControllerScope::SourceController))
    {
        // The ordinary group-loss program already has the required player.
        return None;
    }
    let effects = spec.effects.iter().map(step_event);
    let mut controller = false;
    let mut active = false;
    for effect in effects.clone() {
        let (_, recipient) = effect?;
        match recipient {
            EffectRecipient::AbilityController
            | EffectRecipient::OpponentsOfAbilityController
            | EffectRecipient::AllPlayers => controller = true,
            EffectRecipient::ActivePlayer => active = true,
            _ => return None,
        }
    }
    let mut parameters = Vec::with_capacity(2);
    let controller = controller.then(|| {
        let register = Register::new(0, ValueType::Player);
        parameters.push(register);
        register
    });
    let active = active.then(|| {
        let register = Register::new(u16::from(controller.is_some()), ValueType::Player);
        parameters.push(register);
        register
    });
    let mut slot = u16::from(controller.is_some()) + u16::from(active.is_some());
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: Vec::new(),
    };
    if let Some(controller) = controller {
        crate::compiler_trigger_controller_binding::bind(&mut program, controller);
    }
    for (event, recipient) in effects.flatten() {
        if let (
            Event::LoseLife(amount),
            EffectRecipient::OpponentsOfAbilityController | EffectRecipient::AllPlayers,
        ) = (event, recipient)
        {
            let loss = crate::compiler_player_life_loss::lower_single(
                &NumberExpr::Constant(amount),
                recipient,
            )?;
            let mut operations = crate::compiler_program_sequence::bind(&mut program, loss)?;
            if operations.pop()? != Operation::Return {
                return None;
            }
            program.operations.extend(operations);
            slot = crate::compiler::spell_cantrip::next_register_index(&program)?;
            continue;
        }
        let player = match recipient {
            EffectRecipient::AbilityController => controller?,
            EffectRecipient::ActivePlayer => active?,
            _ => return None,
        };
        event.append(&mut program, player, Register::new(slot, ValueType::Int))?;
        let registers = match event {
            Event::AddMana(_, ManaMeasure::Constant(_)) => 2,
            Event::AddMana(_, ManaMeasure::SourceCounters(_)) => 3,
            _ => 1,
        };
        slot = slot.checked_add(registers)?;
    }
    program.operations.push(Operation::Return);
    Some(program)
}

fn step_event(effect: &EffectSpec) -> Option<(Event<'_>, EffectRecipient)> {
    let (event, player) = match effect {
        EffectSpec::TriggerPlayerDraw { player, count } => {
            (Event::FixedDraw(i64::from(*count)), player)
        }
        EffectSpec::TriggerPlayerChange { effect } => match effect {
            TriggerEffect::GainLife { player, amount } => (Event::GainLife(*amount), player),
            TriggerEffect::LoseLife { player, amount } => (Event::LoseLife(*amount), player),
            TriggerEffect::AddMana {
                player,
                color,
                amount,
            } => (
                Event::AddMana(*color, ManaMeasure::Constant(*amount)),
                player,
            ),
            _ => return None,
        },
        EffectSpec::Primitive(EffectPrimitive::ProduceResources {
            choices,
            recipient,
            stored_kind: None,
            dynamic_count: Some(crate::ResolutionNumberExpression::SourceCounterCount { counter }),
            validation: false,
        }) => {
            let [choice] = choices.as_slice() else {
                return None;
            };
            let [color] = choice.as_slice() else {
                return None;
            };
            let player = match recipient {
                crate::ResourceRecipient::AbilityController => &TriggerPlayer::AbilityController,
                crate::ResourceRecipient::ActivePlayer => &TriggerPlayer::ActivePlayer,
                crate::ResourceRecipient::ActivatingPlayer
                | crate::ResourceRecipient::TargetPlayer => return None,
            };
            (
                Event::AddMana(*color, ManaMeasure::SourceCounters(*counter)),
                player,
            )
        }
        EffectSpec::LoseLife {
            recipient: EffectRecipient::OpponentsOfAbilityController | EffectRecipient::AllPlayers,
            ..
        } => return Event::lower(effect),
        _ => return None,
    };
    let recipient = match player {
        TriggerPlayer::AbilityController => EffectRecipient::AbilityController,
        TriggerPlayer::ActivePlayer => EffectRecipient::ActivePlayer,
        _ => return None,
    };
    Some((event, recipient))
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (leading, rest) = spec.effects.split_first()?;
    if rest.is_empty() || spec.kind == AbilityKind::Static || spec.duration.is_some() {
        return None;
    }
    if spec
        .effects
        .iter()
        .any(|effect| matches!(effect, EffectSpec::CountedObjects { .. }))
    {
        return counted_sequence(spec);
    }
    let (first, recipient) = Event::lower(leading)?;
    let targeted = match recipient {
        EffectRecipient::Target => true,
        EffectRecipient::AbilityController => false,
        _ => return None,
    };
    let following = rest.iter().map(Event::lower);
    if !following
        .clone()
        .all(|effect| effect.is_some_and(|(event, bound)| bound == recipient && event.fixed()))
    {
        return None;
    }
    let mut program = match first {
        Event::Draw(
            NumberExpr::Variable(crate::NumberVariable::ChosenX)
            | NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower),
        ) => {
            // These expressions use the existing parameter or payment receipt.
            let mut single = spec.clone();
            single.effects = vec![leading.clone()];
            let mut program = crate::compiler::lower_one_effect_spec(&single)?;
            if program.operations.pop()? != Operation::Return {
                return None;
            }
            program
        }
        _ => fixed_prefix(first, targeted, spec.kind)?,
    };
    let player = *program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)?;
    if spec.kind == AbilityKind::Triggered && !targeted && !matches!(first, Event::GainLife(_)) {
        crate::compiler_trigger_controller_binding::bind(&mut program, player);
    }

    for (event, _) in following.flatten() {
        if let Event::GainLife(life) = event
            && !targeted
        {
            // A standalone controller life gain also has an ability parameter.
            // Compose that invocation through the ordinary program binder.
            let gain = crate::compiler_numeric::controller_life_gain(&NumberExpr::Constant(life));
            let mut operations = crate::compiler_program_sequence::bind(&mut program, gain)?;
            if operations.pop()? != Operation::Return {
                return None;
            }
            program.operations.extend(operations);
        } else {
            let slot = crate::compiler::spell_cantrip::next_register_index(&program)?;
            event.append(&mut program, player, Register::new(slot, ValueType::Int))?;
        }
    }
    program.operations.push(Operation::Return);
    Some(program)
}

fn counted_sequence(spec: &AbilitySpec) -> Option<Program> {
    let effects = spec
        .effects
        .iter()
        .map(Event::lower)
        .collect::<Option<Vec<_>>>()?;
    let counted = effects.iter().filter_map(|(event, _)| match event {
        Event::Counted(amount, _) => Some(*amount),
        _ => None,
    });
    let target_used = effects
        .iter()
        .any(|(_, recipient)| *recipient == EffectRecipient::Target)
        || counted
            .clone()
            .any(|amount| amount.any_count(ObjectCount::uses_player_target));
    if spec.targets.len() != usize::from(target_used) {
        return None;
    }
    let (mut program, bindings, mut registers) = object_count::invocation(
        spec.kind,
        target_used.then_some(ValueType::Player),
        counted.clone().any(object_count::excludes_source),
    )?;
    for (event, recipient) in effects {
        if let Event::Counted(amount, consumer) = event {
            object_count::append_effect(&mut program, &mut registers, bindings, amount, consumer)?;
        } else {
            let player = match recipient {
                EffectRecipient::AbilityController => bindings.controller,
                EffectRecipient::Target => bindings.target?,
                _ => return None,
            };
            if !event.fixed() {
                return None;
            }
            event.append(&mut program, player, registers.next(ValueType::Int))?;
        }
    }
    program.operations.push(Operation::Return);
    Some(program)
}

pub(super) fn lower_controller_leaf(spec: &AbilitySpec) -> Option<Program> {
    let [effect] = spec.effects.as_slice() else {
        return None;
    };
    let (event, recipient) = Event::lower(effect)?;
    if recipient != EffectRecipient::AbilityController || !event.fixed() {
        return None;
    }
    let mut program = fixed_prefix(event, false, spec.kind)?;
    program.operations.push(Operation::Return);
    Some(program)
}

fn fixed_prefix(first: Event<'_>, targeted: bool, kind: AbilityKind) -> Option<Program> {
    let player = Register::new(0, ValueType::Player);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: Vec::new(),
    };
    if targeted {
        program
            .required_capabilities
            .insert(Capability::TargetValidation);
        program.operations.push(Operation::ValidateTarget {
            target: player,
            target_spec: 1,
        });
    }
    // Keep the invocation layout used by an initial controller life gain.
    let controller_gain = !targeted && matches!(first, Event::GainLife(_));
    if controller_gain {
        program
            .parameters
            .push(Register::new(2, ValueType::Ability));
    }
    if controller_gain && kind == AbilityKind::Triggered {
        program.kind = ProgramKind::TriggerResolution;
    }
    first.append(&mut program, player, Register::new(1, ValueType::Int))?;
    Some(program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ability_spec::{TargetSpecPredicate, one, spell_effects};
    use vizier_rules::ProposalKind;

    #[test]
    fn fixed_player_events_preserve_order_and_bind_the_player_once() {
        for recipient in [EffectRecipient::AbilityController, EffectRecipient::Target] {
            let draw = |count| {
                EffectSpec::Primitive(EffectPrimitive::Draw {
                    count: NumberExpr::Constant(count),
                    recipient,
                })
            };
            let targets = if recipient == EffectRecipient::Target {
                vec![one(TargetSpecPredicate::Player)]
            } else {
                Vec::new()
            };
            let spec = AbilitySpec::from_ast(&spell_effects(
                targets,
                vec![
                    draw(2),
                    EffectSpec::LoseLife {
                        amount: NumberExpr::Constant(3),
                        recipient,
                    },
                    EffectSpec::Primitive(EffectPrimitive::LifeGain {
                        amount: NumberExpr::Constant(4),
                        recipient,
                    }),
                    draw(1),
                ],
                None,
            ));
            let program = lower(&spec).expect("ordered effects");
            crate::default_ruleset().unwrap().verify(&program).unwrap();
            let player = program.parameters[0];
            let mut instructions = program.operations.as_slice();
            if recipient == EffectRecipient::Target {
                let (validation, following) = instructions.split_first().unwrap();
                assert_eq!(
                    *validation,
                    Operation::ValidateTarget {
                        target: player,
                        target_spec: 1
                    }
                );
                instructions = following;
            }
            let (effects, end) = instructions.split_at(instructions.len() - 1);
            assert_eq!(end, &[Operation::Return]);
            let proposals: Vec<_> = effects
                .chunks(2)
                .map(|pair| {
                    let [
                        Operation::ConstInt { out, value },
                        Operation::ProposeEvent { kind, inputs },
                    ] = pair
                    else {
                        panic!("constant proposal pair: {pair:?}");
                    };
                    assert_eq!(inputs, &[player, *out]);
                    (*kind, *value)
                })
                .collect();
            assert_eq!(
                proposals,
                [
                    (ProposalKind::Draw, 2),
                    (ProposalKind::LifeChange, -3),
                    (ProposalKind::LifeChange, 4),
                    (ProposalKind::Draw, 1),
                ]
            );
        }
    }
}
