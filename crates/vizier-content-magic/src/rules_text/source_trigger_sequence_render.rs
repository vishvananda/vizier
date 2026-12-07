//! Decode ordered source-counter, controller-life and draw instructions.
use super::{
    decode::ProgramDecoder,
    fragments::TokenBuilder,
    token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, DefinitionCatalog, NumberExpr};
use vizier_rules::{Operation, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("ordered source counter life draw");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::ConstInt {
            out: quantity,
            value: amount,
        },
        Operation::ConstInt {
            out: kind,
            value: counter,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: counters,
        },
        Operation::ConstInt {
            out: life_register,
            value: life,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: life_inputs,
        },
        Operation::ConstInt {
            out: draw_register,
            value: draw,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [source, counter_register, amount_register] = counters.as_slice() else {
        return Err(invalid());
    };
    let [player, life_amount] = life_inputs.as_slice() else {
        return Err(invalid());
    };
    if source.value_type != ValueType::Target
        || !program.parameters.contains(source)
        || counter_register != kind
        || amount_register != quantity
        || life_amount != life_register
        || draw_inputs.as_slice() != [*player, *draw_register]
        || *amount <= 0
        || *life <= 0
        || *draw <= 0
    {
        return Err(invalid());
    }
    ProgramDecoder::new(program)?.require_player_parameter(*player)?;
    let counter = crate::CounterKind::from_runtime_tag(*counter).ok_or_else(invalid)?;
    let mut out = TokenBuilder::default();
    out.text("put ");
    if *amount == 1 {
        out.text(counter.source_article());
    } else {
        out.token(number(*amount, NumberStyle::Word));
        out.text(" ");
    }
    out.token(RulesTextToken::Counter(counter));
    out.text(if *amount == 1 {
        " on this creature, then you gain "
    } else {
        "s on this creature, then you gain "
    });
    out.token(number(*life, NumberStyle::Digits));
    out.text(" life and draw ");
    if *draw == 1 {
        out.text("a card.");
    } else {
        out.token(number(*draw, NumberStyle::Word));
        out.text(" cards.");
    }
    Ok(out.finish())
}

fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style,
    })
}
