//! Canonical CR 701.48 program: Lesson, discard to draw, or neither.
use vizier_rules::{
    Capability, DecisionKind, ObjectPredicate, Operation, Program, ProgramKind, Register,
    SelectorKind, ValueType,
};

#[must_use]
pub fn learn_program(kind: ProgramKind) -> Option<Program> {
    learn_program_with_prefix(kind, None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearnPrefix {
    Draw(i64),
    GainLife(i64),
}

#[must_use]
pub fn learn_program_with_prefix(
    kind: ProgramKind,
    prefix: Option<LearnPrefix>,
) -> Option<Program> {
    learn_program_with_prefix_at(kind, prefix, 0)
}

/// Builds Learn after a primary resolution program whose highest register has
/// `register_offset` as its index. Register zero remains the shared controller.
#[must_use]
pub fn learn_program_with_prefix_at(
    kind: ProgramKind,
    prefix: Option<LearnPrefix>,
    register_offset: u16,
) -> Option<Program> {
    learn_program_with_controller_at(
        kind,
        prefix,
        Register::new(0, ValueType::Player),
        register_offset,
    )
}

/// Builds Learn around a controller parameter shared with a primary program.
#[must_use]
pub fn learn_program_with_controller_at(
    kind: ProgramKind,
    prefix: Option<LearnPrefix>,
    player: Register,
    register_offset: u16,
) -> Option<Program> {
    if !matches!(
        kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || player.value_type != ValueType::Player
    {
        return None;
    }
    let options = Register::new(
        register_offset.checked_add(1)?,
        ValueType::DecisionOptionSet,
    );
    let lesson = Register::new(register_offset.checked_add(2)?, ValueType::Bool);
    let rummage = Register::new(register_offset.checked_add(3)?, ValueType::Bool);
    // Above the registers of the discard branch and of a prefix.
    let subtype = Register::new(register_offset.checked_add(11)?, ValueType::Subtype);
    let mut discard = crate::discard_followup_program(1, kind)?;
    // The nested program shares only its controller parameter. Keep registers
    // disjoint from the two answers retained by the enclosing Learn program.
    let discard_offset = register_offset.checked_add(4)?;
    for operation in &mut discard.operations {
        shift(operation, discard_offset, player)?;
    }
    discard.operations.pop();
    let choose = |out, slot| Operation::Choose {
        out,
        player,
        options,
        kind: DecisionKind::Boolean,
        continuation_slot: slot,
        maximum: 1,
    };
    let mut capabilities = discard.required_capabilities;
    capabilities.insert(Capability::PlayerDecision);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            choose(lesson, 1),
            Operation::If {
                condition: lesson,
                // The Lesson is one card from outside the game with that
                // subtype (rule 701.48a).
                then_operations: vec![
                    Operation::ConstSubtype {
                        out: subtype,
                        value: "Lesson".to_owned(),
                    },
                    Operation::ChooseOutsideCard {
                        player,
                        predicate: ObjectPredicate::Subtype(0),
                        inputs: vec![subtype],
                        also: None,
                        top_of_library: false,
                        reveal: true,
                        continuation_slot: 2,
                    },
                ],
                else_operations: vec![
                    choose(rummage, 3),
                    Operation::If {
                        condition: rummage,
                        then_operations: discard.operations,
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Return,
        ],
    };
    if let Some(prefix) = prefix {
        let (value, event, capability) = match prefix {
            LearnPrefix::Draw(value) => (
                value,
                vizier_rules::ProposalKind::Draw,
                Capability::DrawProposal,
            ),
            LearnPrefix::GainLife(value) => (
                value,
                vizier_rules::ProposalKind::LifeChange,
                Capability::LifeChangeProposal,
            ),
        };
        if value <= 0 {
            return None;
        }
        let count = Register::new(register_offset.checked_add(10)?, ValueType::Int);
        program.required_capabilities.insert(capability);
        program.operations.splice(
            0..0,
            [
                Operation::ConstInt { out: count, value },
                Operation::ProposeEvent {
                    kind: event,
                    inputs: vec![player, count],
                },
            ],
        );
    }
    Some(program)
}

fn shift(operation: &mut Operation, amount: u16, player: Register) -> Option<()> {
    let shift_register = |register: &mut Register| -> Option<()> {
        if register.index == 0 {
            *register = player;
        } else {
            register.index = register.index.checked_add(amount)?;
        }
        Some(())
    };
    match operation {
        Operation::Query { inputs, .. } | Operation::ApplyAction { inputs, .. } => {
            // ApplyAction has no output; Query's output is shifted below.
            for input in inputs {
                shift_register(input)?;
            }
            if let Operation::Query { out, .. } = operation {
                shift_register(out)?;
            }
        }
        Operation::ConstInt { out, .. } => shift_register(out)?,
        Operation::CompareInt {
            out, left, right, ..
        } => {
            shift_register(out)?;
            shift_register(left)?;
            shift_register(right)?;
        }
        Operation::If {
            condition,
            then_operations,
            else_operations,
        } => {
            shift_register(condition)?;
            for child in then_operations.iter_mut().chain(else_operations) {
                self::shift(child, amount, player)?;
            }
        }
        Operation::ProposeEvent { inputs, .. } => {
            for input in inputs {
                shift_register(input)?;
            }
        }
        Operation::Return => {}
        _ => unreachable!("canonical discard program operation"),
    }
    Some(())
}

#[must_use]
pub fn decode_learn(program: &Program) -> bool {
    decode_learn_prefix(program).is_some() || decode_learn_suffix(program).is_some()
}

#[must_use]
pub fn decode_learn_prefix(program: &Program) -> Option<Option<LearnPrefix>> {
    if learn_program(program.kind).as_ref() == Some(program) {
        return Some(None);
    }
    let [
        Operation::ConstInt { value, .. },
        Operation::ProposeEvent { kind, .. },
        ..,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let prefix = match kind {
        vizier_rules::ProposalKind::Draw => LearnPrefix::Draw(*value),
        vizier_rules::ProposalKind::LifeChange => LearnPrefix::GainLife(*value),
        _ => return None,
    };
    (learn_program_with_prefix(program.kind, Some(prefix)).as_ref() == Some(program))
        .then_some(Some(prefix))
}

/// Removes a canonical Learn action appended after a primary resolution.
#[must_use]
pub fn decode_learn_suffix(program: &Program) -> Option<Program> {
    if decode_learn_prefix(program).is_some() {
        return None;
    }
    for (start, operation) in program.operations.iter().enumerate() {
        if start == 0 {
            continue;
        }
        let Operation::Select {
            out,
            selector: SelectorKind::BooleanOptions,
            inputs,
            maximum: 2,
        } = operation
        else {
            continue;
        };
        if !inputs.is_empty() {
            continue;
        }
        let Some(Operation::Choose {
            player,
            kind: vizier_rules::DecisionKind::Boolean,
            ..
        }) = program.operations.get(start + 1)
        else {
            continue;
        };
        let Some(register_offset) = out.index.checked_sub(1) else {
            continue;
        };
        let Some(learn) =
            learn_program_with_controller_at(program.kind, None, *player, register_offset)
        else {
            continue;
        };
        if !program.parameters.contains(player)
            || program.operations.get(start..) != Some(learn.operations.as_slice())
        {
            continue;
        }
        let mut primary = program.clone();
        primary.operations.truncate(start);
        primary.operations.push(Operation::Return);
        if primary.parameters.last() == Some(player) {
            primary.parameters.pop();
        }
        return Some(primary);
    }
    None
}
