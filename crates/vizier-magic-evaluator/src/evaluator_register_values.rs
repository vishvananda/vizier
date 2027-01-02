pub fn int_value(registers: &RegisterFile, register: u16) -> Result<i64, EvaluationError> {
    let RuntimeValue::Int(value) = require(registers, register, ValueType::Int)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

pub fn player_value(registers: &RegisterFile, register: u16) -> Result<PlayerId, EvaluationError> {
    let RuntimeValue::Player(value) = require(registers, register, ValueType::Player)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

pub fn player_set_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<&[PlayerId], EvaluationError> {
    let RuntimeValue::PlayerSet(value) = require(registers, register, ValueType::PlayerSet)? else {
        unreachable!("require checked the value type")
    };
    Ok(value)
}

pub fn object_set_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<&[ObjectReference], EvaluationError> {
    let RuntimeValue::ObjectSet(value) = require(registers, register, ValueType::ObjectSet)? else {
        unreachable!("require checked the value type")
    };
    Ok(value)
}

pub fn target_set_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<&[TargetRef], EvaluationError> {
    let RuntimeValue::TargetSet(value) = require(registers, register, ValueType::TargetSet)? else {
        unreachable!("require checked the value type")
    };
    Ok(value)
}

pub fn subtype_value(registers: &RegisterFile, register: u16) -> Result<&str, EvaluationError> {
    let RuntimeValue::Subtype(value) = require(registers, register, ValueType::Subtype)? else {
        // A chosen type or gathered answers have no literal subtype word.
        return Err(EvaluationError::UnsupportedOperation(
            "literal subtype word",
        ));
    };
    Ok(value)
}

fn region_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<ObjectLocation, EvaluationError> {
    let RuntimeValue::Region(value) = require(registers, register, ValueType::Region)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

fn token_definition_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<TokenDefId, EvaluationError> {
    let RuntimeValue::TokenDefinition(value) = require(registers, register, ValueType::Definition)?
    else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

fn target_value(registers: &RegisterFile, register: u16) -> Result<&TargetRef, EvaluationError> {
    let RuntimeValue::Target(value) = require(registers, register, ValueType::Target)? else {
        unreachable!("require checked the value type")
    };
    Ok(value)
}

fn bool_value(registers: &RegisterFile, register: u16) -> Result<bool, EvaluationError> {
    let RuntimeValue::Bool(value) = require(registers, register, ValueType::Bool)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

pub fn object_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<&ObjectReference, EvaluationError> {
    let RuntimeValue::Object(value) = require(registers, register, ValueType::Object)? else {
        unreachable!("require checked the value type")
    };
    Ok(value)
}

pub fn ability_value(
    registers: &RegisterFile,
    register: u16,
) -> Result<vizier_content_magic::AbilityDefId, EvaluationError> {
    let RuntimeValue::Ability(value) = require(registers, register, ValueType::Ability)? else {
        unreachable!("require checked the value type")
    };
    Ok(*value)
}

fn target_reference(registers: &RegisterFile, register: u16) -> Result<TargetRef, EvaluationError> {
    match registers.get(register) {
        Some(RuntimeValue::Target(value)) => Ok(value.clone()),
        Some(RuntimeValue::Player(value)) => Ok(TargetRef::Player(*value)),
        Some(value) => Err(EvaluationError::RegisterType {
            register,
            expected: ValueType::Target,
            actual: value.value_type(),
        }),
        None => Err(EvaluationError::MissingRegister(register)),
    }
}
