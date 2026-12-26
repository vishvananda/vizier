//! "+2/-2 or -2/+2": one of the printed pairs is chosen as the instruction
//! that reads it resolves (rule 608.2d). The pair of instructions is the
//! same as a resolution choice between that instruction with each pair
//! written into it, and the owner of that choice lowers it.
//!
//! A pair that the enchanted creature gets keeps its own owner
//! (`attachment::chosen_pump`).
//!
//! Work: one pass over the instructions, and one copy of the reading
//! instruction for each printed pair.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use crate::gather::Gather as _;

/// The program with each choice of a pair and the instruction after it in the
/// form of one resolution choice. `None` if the program has no such pair.
pub(super) fn rewritten(program: &ir::Program) -> Option<ir::Program> {
    let mut instructions = Vec::new();
    let mut rest = program.instructions.as_slice();
    let mut found = false;
    while let Some((first, after)) = rest.split_first() {
        if let Some((second, after)) = after.split_first()
            && let Some(choice) = choice(first, second)
        {
            instructions.push(choice);
            rest = after;
            found = true;
        } else {
            instructions.push(first.clone());
            rest = after;
        }
    }
    found.then_some(ir::Program { instructions })
}

fn choice(first: &ir::Instruction, second: &ir::Instruction) -> Option<ir::Instruction> {
    let ir::Instruction::Effect {
        operation: ir::Operation::ChoosePowerToughness { player, options },
        result: chosen,
    } = first
    else {
        return None;
    };
    let options = options
        .iter()
        .map(|pair| with_pair(second, chosen.0, *pair))
        .gather::<Option<Vec<_>>>()?;
    Some(ir::Instruction::ChooseOne {
        decider: player.clone(),
        options,
        offered: None,
    })
}

/// The instruction with the pair in the place of each read of the choice.
fn with_pair(
    instruction: &ir::Instruction,
    chosen: u32,
    (power, toughness): (i64, i64),
) -> Option<ir::Program> {
    let mut instruction = instruction.clone();
    let ir::Instruction::Effect {
        operation:
            ir::Operation::CreateContinuousEffect {
                affected, changes, ..
            },
        ..
    } = &mut instruction
    else {
        return None;
    };
    if matches!(
        affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(
            ir::ObjectRef::AttachedToCurrentOrLastKnown(_)
        ))
    ) {
        return None;
    }
    let [
        ir::Change::Pump {
            power: first,
            toughness: second,
        },
    ] = changes.as_mut_slice()
    else {
        return None;
    };
    for (value, part, number) in [(first, false, power), (second, true, toughness)] {
        let ir::Expr::ChosenPowerToughness {
            result,
            toughness: read,
        } = value
        else {
            return None;
        };
        if result.0 != chosen || *read != part {
            return None;
        }
        *value = ir::Expr::Constant(number);
    }
    Some(ir::Program {
        instructions: vec![instruction],
    })
}
