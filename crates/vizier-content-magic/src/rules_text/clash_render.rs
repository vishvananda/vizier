//! Decode clash's captured branch and render the canonical surrounding effects.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr};
use vizier_rules::{ActionKind, CLASH_WIN_CAPTURE, Operation, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "clash resolution program",
        ))?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("captured clash composition");
    ProgramDecoder::new(program)?;
    let index = program
        .operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::Clash,
                    ..
                }
            )
        })
        .ok_or_else(invalid)?;
    let Operation::ApplyAction {
        inputs,
        continuation_slot: Some(_),
        ..
    } = &program.operations[index]
    else {
        return Err(invalid());
    };
    let [controller, repeat] = inputs.as_slice() else {
        return Err(invalid());
    };
    if controller.value_type != ValueType::Player {
        return Err(invalid());
    }
    let (repeat_operation, prefix) = program.operations[..index]
        .split_last()
        .ok_or_else(invalid)?;
    let Operation::ConstBool {
        out: repeat_out,
        value: repeating,
    } = repeat_operation
    else {
        return Err(invalid());
    };
    if repeat_out != repeat {
        return Err(invalid());
    }
    let repeating = *repeating;
    let [
        Operation::LoadCapture {
            out,
            capture_tag: CLASH_WIN_CAPTURE,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = &program.operations[index + 1..]
    else {
        return Err(invalid());
    };
    if out != condition || !else_operations.is_empty() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.trigger.is_some() {
        output.text("When ");
        output.extend(object_subject(catalog, face, false));
        output.text(" enters, ");
    }
    let mut draw = None;
    let mut loss = None;
    if !prefix.len().is_multiple_of(2) {
        return Err(invalid());
    }
    for pair in prefix.as_chunks::<2>().0 {
        let [
            Operation::ConstInt {
                out: amount_register,
                value: amount,
            },
            Operation::ProposeEvent { kind, inputs },
        ] = pair
        else {
            return Err(invalid());
        };
        if inputs.as_slice() != [*controller, *amount_register] {
            return Err(invalid());
        }
        match kind {
            ProposalKind::Draw if *amount > 0 && draw.is_none() => draw = Some(*amount),
            ProposalKind::LifeChange if *amount < 0 && loss.is_none() && draw.is_none() => {
                loss = Some(-amount);
            }
            _ => return Err(invalid()),
        }
    }
    if let Some(loss) = loss {
        output.text("You lose ");
        number(&mut output, loss, NumberStyle::Digits);
        output.text(" life and ");
    }
    if let Some(count) = draw {
        output.text(if loss.is_some() { "draw " } else { "Draw " });
        if count == 1 {
            output.text("a card");
        } else {
            number(&mut output, count, NumberStyle::Word);
            output.text(" cards");
        }
        output.text(if loss.is_some() { ", then " } else { ". " });
    }
    output.text(if ability.trigger.is_some() || loss.is_some() {
        "clash with an opponent."
    } else {
        "Clash with an opponent."
    });
    if repeating {
        if !then_operations.is_empty() || draw.is_none() {
            return Err(invalid());
        }
        output.text(" If you win, repeat this process.");
    } else if !then_operations.is_empty() {
        output.text(" If you win, ");
        let mut branch = program.clone();
        branch.captures.clear();
        branch
            .parameters
            .retain(|p| p != controller || p.value_type == ValueType::Target);
        branch.operations.clone_from(then_operations);
        branch.operations.push(Operation::Return);
        let branch_decoder = ProgramDecoder::new(&branch)?;
        if then_operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    ..
                }
            )
        }) {
            let change = branch_decoder.counter_change_impl()?;
            let Some(NumberExpr::Constant(amount)) = change.amount else {
                return Err(invalid());
            };
            output.text("put ");
            if amount == 1 {
                output.text("a ");
            } else {
                number(&mut output, amount, NumberStyle::Word);
                output.text(" ");
            }
            output.token(RulesTextToken::Counter(change.counter));
            output.text(if amount == 1 { " on " } else { "s on " });
            output.extend(object_subject(catalog, face, false));
            output.text(".");
        } else {
            branch.parameters.clone_from(&program.parameters);
            let branch_decoder = ProgramDecoder::new(&branch)?;
            if branch_decoder.zone_move_source()? != AbilityZone::Hand {
                return Err(invalid());
            }
            output.text("return ");
            output.token(RulesTextToken::CardName(face.card_name));
            output.text(" to its owner's hand.");
        }
    }
    Ok(output.finish())
}

fn number(output: &mut TokenBuilder, value: i64, style: NumberStyle) {
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style,
    }));
}
