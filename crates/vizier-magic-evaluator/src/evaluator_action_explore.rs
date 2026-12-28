use vizier_rules::{ActionKind, Register};

use super::super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, player_value, target_value,
};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [explorer, actor] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Explore));
    };
    player_value(registers, actor.index)?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Explore {
        explorer: target_value(registers, explorer.index)?.clone(),
    }));
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::{CoreActionEffect, ProgramEffect, Register, RegisterFile, evaluate};
    use crate::RuntimeValue;
    use crate::state::TargetRef;
    use vizier_core::{ObjectId, PlayerId};
    use vizier_rules::ValueType;

    pub fn explore_preserves_the_exploring_object() {
        let explorer = ObjectId::from_parts(7, 1);
        let player = PlayerId(2);
        let source = Register::new(0, ValueType::Target);
        let controller = Register::new(1, ValueType::Player);
        let mut registers = RegisterFile::new(2);
        registers.insert(
            source.index,
            RuntimeValue::Target(TargetRef::Object(explorer)),
        );
        registers.insert(controller.index, RuntimeValue::Player(player));
        let mut effects = Vec::new();
        evaluate(&[source, controller], &registers, &mut effects).unwrap();
        assert!(matches!(effects.as_slice(), [ProgramEffect::CoreAction(
            CoreActionEffect::Explore { explorer: TargetRef::Object(actual) }
        )] if *actual == explorer));
    }
}
