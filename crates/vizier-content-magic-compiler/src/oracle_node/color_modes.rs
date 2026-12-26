//! "Choose a color", where an instruction that follows needs the color as a
//! printed word: hexproof from that color is one keyword for each color, and no
//! effect holds a register for it. The choice is made as the ability resolves
//! (rule 608.2d), so it becomes one resolution choice of five instructions, each
//! with one color written in (rule 702.11d). Targets are shared.
use oracle_ir_grammar::model::ir;
use serde_json::Value;

/// The program as a choice of one branch for each color, or nothing for a
/// program that keeps its choice.
pub(super) fn expand(program: &ir::Program) -> Option<ir::Program> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers,
                    kind: ir::ValueKind::Color,
                    terms,
                },
            ..
        },
        rest @ ..,
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if !super::chosen::public_controller(choosers, terms)
        || !super::chosen::exactly(terms, 1)
        || terms.ordered
        || !any_color(&terms.options)
    {
        return None;
    }
    let rest = serde_json::to_value(ir::Program {
        instructions: rest.to_vec(),
    })
    .ok()?;
    let chosen = serde_json::to_value(ir::ObjectFilter::Chosen(ir::ValueKind::Color)).ok()?;
    if !grants_hexproof_from(&rest, &chosen) {
        return None;
    }
    let becomes = serde_json::to_value(ir::Change::ChosenColor {
        mode: ir::ChangeMode::Set,
    })
    .ok()?;
    let options = [
        ir::ManaColor::White,
        ir::ManaColor::Blue,
        ir::ManaColor::Black,
        ir::ManaColor::Red,
        ir::ManaColor::Green,
    ]
    .into_iter()
    .map(|color| {
        let written = [
            (
                chosen.clone(),
                serde_json::to_value(ir::ObjectFilter::Color(color.clone())).ok()?,
            ),
            (
                becomes.clone(),
                serde_json::to_value(ir::Change::Colors {
                    mode: ir::ChangeMode::Set,
                    colors: vec![color],
                })
                .ok()?,
            ),
        ];
        let mut branch = rest.clone();
        write_in(&mut branch, &written);
        serde_json::from_value::<ir::Program>(branch).ok()
    })
    .collect::<Option<Vec<_>>>()?;
    Some(ir::Program {
        instructions: vec![ir::Instruction::ChooseOne {
            decider: ir::PlayerRef::AbilityController,
            options,
            offered: None,
        }],
    })
}

/// Whether the choice leaves out no color.
fn any_color(options: &[ir::Operand]) -> bool {
    options.is_empty()
        || matches!(options, [ir::Operand::Term { family, form, operands }]
            if family == "ChoosableColor" && form == "AnyColor" && operands.is_empty())
}

/// Whether some keyword of the instructions is hexproof from the chosen color.
fn grants_hexproof_from(value: &Value, chosen: &Value) -> bool {
    match value {
        Value::Object(fields) => {
            (fields
                .get("kind")
                .is_some_and(|kind| kind == "HexproofFrom")
                && holds(value, chosen))
                || fields
                    .values()
                    .any(|field| grants_hexproof_from(field, chosen))
        }
        Value::Array(items) => items.iter().any(|item| grants_hexproof_from(item, chosen)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

fn holds(value: &Value, part: &Value) -> bool {
    value == part
        || match value {
            Value::Object(fields) => fields.values().any(|field| holds(field, part)),
            Value::Array(items) => items.iter().any(|item| holds(item, part)),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
        }
}

fn write_in(value: &mut Value, written: &[(Value, Value)]) {
    if let Some((_, color)) = written.iter().find(|(word, _)| word == value) {
        value.clone_from(color);
        return;
    }
    match value {
        Value::Object(fields) => {
            for field in fields.values_mut() {
                write_in(field, written);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| write_in(item, written)),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}
