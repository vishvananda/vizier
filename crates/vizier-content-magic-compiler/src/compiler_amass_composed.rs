use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, PermanentType,
    ResolutionNumberExpression,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, Register, ValueType};

pub(super) fn lower_program(spec: &AbilitySpec) -> Option<Program> {
    let primary_spec = primary_spec(spec)?;
    let EffectSpec::Amass {
        subtype, amount, ..
    } = &spec.effects[1]
    else {
        return None;
    };
    let mut program = crate::compiler::lower_spec(&primary_spec);
    let player = player_parameter(&mut program)?;
    let amount_register = next_register(&program)?;
    append_amass(&mut program, player, amount_register, *amount, subtype);
    Some(program)
}

pub(super) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let [primary_effect, EffectSpec::Amass { .. }] = spec.effects.as_slice() else {
        return None;
    };
    supported_effect(primary_effect).then_some(())?;

    let mut primary_spec = spec.clone();
    primary_spec.effects = vec![primary_effect.clone()];
    Some(primary_spec)
}

pub(crate) fn supported_effect(effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::Pump {
            recipient: EffectRecipient::Target,
            ..
        }
        | EffectSpec::CounterTargetUnlessControllerPays(_)
        | EffectSpec::Primitive(crate::EffectPrimitive::RevealHandAndChooseDiscard { .. }) => true,
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(1),
            token,
        } if token.permanent_types == [PermanentType::Artifact]
            && token.subtypes == ["Treasure"] =>
        {
            true
        }
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)) => {
            movement.destination == crate::ZoneMoveDestination::OwnerHand
                && movement.granted.is_none()
                && !movement.exile_on_departure
        }
        _ => false,
    }
}

pub(super) fn player_parameter(program: &mut Program) -> Option<Register> {
    if let Some(chooser) = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::RevealHandDiscardByChooser,
                inputs,
                ..
            } => inputs.get(1).copied(),
            _ => None,
        })
    {
        return program.parameters.contains(&chooser).then_some(chooser);
    }

    if let Some(player) = program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == ValueType::Player)
    {
        return Some(*player);
    }

    let index = u16::try_from(program.parameters.len()).ok()?;
    for operation in &mut program.operations {
        match operation {
            Operation::ValidateTarget { target, .. } => shift_register(target, index)?,
            Operation::ConstInt { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ConstDuration { out, .. } => shift_register(out, index)?,
            Operation::Capture { value, .. } => shift_register(value, index)?,
            Operation::Query { out, inputs, .. } => {
                shift_register(out, index)?;
                for input in inputs {
                    shift_register(input, index)?;
                }
            }
            Operation::ResolveRegion { out, owner, .. } => {
                shift_register(out, index)?;
                if let Some(owner) = owner {
                    shift_register(owner, index)?;
                }
            }
            Operation::ApplyAction { inputs, .. } | Operation::ProposeEvent { inputs, .. } => {
                for input in inputs {
                    shift_register(input, index)?;
                }
            }
            Operation::Return => {}
            _ => return None,
        }
    }
    let player = Register::new(index, ValueType::Player);
    program.parameters.push(player);
    Some(player)
}

fn shift_register(register: &mut Register, insertion: u16) -> Option<()> {
    if register.index >= insertion {
        register.index = register.index.checked_add(1)?;
    }
    Some(())
}

pub(super) fn next_register(program: &Program) -> Option<u16> {
    let mut maximum = program
        .parameters
        .iter()
        .map(|parameter| parameter.index)
        .max()
        .unwrap_or(0);
    for operation in &program.operations {
        match operation {
            Operation::ValidateTarget { target, .. } => maximum = maximum.max(target.index),
            Operation::ConstInt { out, .. }
            | Operation::ConstBool { out, .. }
            | Operation::ConstDuration { out, .. }
            | Operation::ConstSubtype { out, .. } => maximum = maximum.max(out.index),
            Operation::Capture { value, .. } => maximum = maximum.max(value.index),
            Operation::ApplyAction { inputs, .. } | Operation::ProposeEvent { inputs, .. } => {
                if let Some(index) = inputs.iter().map(|input| input.index).max() {
                    maximum = maximum.max(index);
                }
            }
            Operation::Query { out, inputs, .. } => {
                maximum = maximum.max(out.index);
                if let Some(index) = inputs.iter().map(|input| input.index).max() {
                    maximum = maximum.max(index);
                }
            }
            Operation::ResolveRegion { out, owner, .. } => {
                maximum = maximum.max(out.index);
                if let Some(owner) = owner {
                    maximum = maximum.max(owner.index);
                }
            }
            Operation::Return => {}
            _ => return None,
        }
    }
    maximum.checked_add(2)?;
    maximum.checked_add(1)
}

fn append_amass(
    program: &mut Program,
    player: Register,
    amount_register: u16,
    amount: u16,
    subtype: &str,
) {
    debug_assert!(matches!(program.operations.last(), Some(Operation::Return)));
    program.operations.pop();
    let amount_register = Register::new(amount_register, ValueType::Int);
    let subtype_register = Register::new(amount_register.index + 1, ValueType::Subtype);
    program.operations.extend([
        Operation::ConstInt {
            out: amount_register,
            value: i64::from(amount),
        },
        Operation::ConstSubtype {
            out: subtype_register,
            value: subtype.to_owned(),
        },
        Operation::ApplyAction {
            kind: ActionKind::Amass,
            inputs: vec![player, amount_register, subtype_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::Amass));
}
