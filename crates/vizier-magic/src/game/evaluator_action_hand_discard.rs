//! One typed evaluator for hand discard with a look or a public reveal.
use super::super::{
    CoreActionEffect, EvaluationError, HandDiscardFilter, ProgramEffect, RegisterFile, int_value,
    player_value,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let (player, chooser, count, reveal, filter, optional) = match (kind, inputs) {
        (ActionKind::TargetHandDiscardByChooser, [player, chooser, count]) => (
            player,
            chooser,
            count,
            false,
            HandDiscardFilter::ExcludedTypes(0),
            false,
        ),
        (ActionKind::RevealHandDiscardByChooser, [player, chooser, count, excluded]) => {
            let excluded_types = u8::try_from(int_value(registers, excluded.index)?)
                .map_err(|_| EvaluationError::UnsupportedAction(kind))?;
            if excluded_types != vizier_content_magic::PermanentType::Land.runtime_bit() {
                return Err(EvaluationError::UnsupportedAction(kind));
            }
            (
                player,
                chooser,
                count,
                true,
                HandDiscardFilter::ExcludedTypes(excluded_types),
                false,
            )
        }
        (ActionKind::RevealHandSpellDiscardByChooser, [player, chooser, count, operand]) => {
            let types = vizier_rules::RevealedHandSpellTypes::from_operand(int_value(
                registers,
                operand.index,
            )?)
            .ok_or(EvaluationError::UnsupportedAction(kind))?;
            (
                player,
                chooser,
                count,
                true,
                HandDiscardFilter::SpellTypes(types),
                false,
            )
        }
        (ActionKind::TargetHandOptionalNonlandDiscardByChooser, [player, chooser, count]) => (
            player,
            chooser,
            count,
            false,
            HandDiscardFilter::ExcludedTypes(
                vizier_content_magic::PermanentType::Land.runtime_bit(),
            ),
            true,
        ),
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    // A separate chooser operand encodes an instruction to look at the
    // hand, even when that player turns out to be the target or X is zero.
    let look = !reveal && player != chooser;
    let count = int_value(registers, count.index)?;
    if count == 0 && !look && !reveal {
        return Ok(());
    }
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::TargetHandDiscardByChooser {
            player: player_value(registers, player.index)?,
            chooser: player_value(registers, chooser.index)?,
            count,
            look,
            reveal,
            filter,
            optional,
        },
    ));
    Ok(())
}

#[cfg(test)]
mod spell_filter_tests {
    use super::*;
    use crate::game::evaluator::RuntimeValue;
    use vizier_core::PlayerId;
    use vizier_rules::ValueType;

    #[test]
    fn positive_filter_is_distinct_and_unknown_operands_refuse() {
        let mut registers = RegisterFile::new(4);
        registers.insert(0, RuntimeValue::Player(PlayerId(2)));
        registers.insert(1, RuntimeValue::Player(PlayerId(1)));
        registers.insert(2, RuntimeValue::Int(1));
        let inputs = [
            Register::new(0, ValueType::Player),
            Register::new(1, ValueType::Player),
            Register::new(2, ValueType::Int),
            Register::new(3, ValueType::Int),
        ];
        for (operand, expected) in [
            (1, vizier_rules::RevealedHandSpellTypes::Instant),
            (2, vizier_rules::RevealedHandSpellTypes::Sorcery),
            (3, vizier_rules::RevealedHandSpellTypes::InstantOrSorcery),
        ] {
            registers.insert(3, RuntimeValue::Int(operand));
            let mut effects = Vec::new();
            evaluate(
                ActionKind::RevealHandSpellDiscardByChooser,
                &inputs,
                &registers,
                &mut effects,
            )
            .unwrap();
            assert!(
                matches!(effects.as_slice(), [ProgramEffect::CoreAction(CoreActionEffect::TargetHandDiscardByChooser { player: PlayerId(2), chooser: PlayerId(1), reveal: true, filter: HandDiscardFilter::SpellTypes(actual), .. })] if *actual == expected)
            );
        }
        for operand in [-1, 0, 4, 255] {
            registers.insert(3, RuntimeValue::Int(operand));
            assert!(
                evaluate(
                    ActionKind::RevealHandSpellDiscardByChooser,
                    &inputs,
                    &registers,
                    &mut Vec::new()
                )
                .is_err()
            );
        }
    }
}
