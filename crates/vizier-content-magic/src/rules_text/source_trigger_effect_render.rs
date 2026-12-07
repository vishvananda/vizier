//! Shared rendering of ordinary source counter, pump, draw and life instructions.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, append_power_toughness_modifier};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, NumberExpr, StaticOperation, decode_static_operation,
};
use vizier_rules::{DurationKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Ok(tokens) = super::source_trigger_sequence_render::render(catalog, ability) {
        return Ok(tokens);
    }
    let error = RulesTextErrorKind::InvalidProgramShape("source trigger effect");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(error.clone())?;
    if let Some(body) =
        super::contract_render::inspected_library_body(catalog, ability, program, false)?
    {
        return Ok(body);
    }
    let decoder = ProgramDecoder::new(program)?;
    if program
        .operations
        .iter()
        .filter(|operation| matches!(operation, vizier_rules::Operation::ProposeEvent { .. }))
        .count()
        > 1
    {
        return Err(error);
    }
    let mut output = TokenBuilder::default();
    if let Ok([player, count]) = decoder.proposal(ProposalKind::Draw) {
        decoder.require_player_parameter(*player)?;
        output.text("draw ");
        let count = decoder.integer(*count)?;
        if count == 1 {
            output.text("a card.");
        } else {
            output.token(number(count));
            output.text(" cards.");
        }
    } else if let Ok([player, amount]) = decoder.proposal(ProposalKind::LifeChange) {
        decoder.require_player_parameter(*player)?;
        output.text("you gain ");
        output.token(number(decoder.integer(*amount)?));
        output.text(" life.");
    } else if let Ok([source, _, amount]) = decoder.proposal(ProposalKind::CounterChange) {
        if program.parameters.as_slice() != [*source] {
            return Err(error);
        }
        let change = decoder.counter_change()?;
        let amount = decoder.integer(*amount)?;
        if amount <= 0 {
            return Err(error);
        }
        if ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
        {
            output.text("you may ");
        }
        output.text("put ");
        if amount == 1 {
            output.text(super::fragments::counter_indefinite_article(change.counter));
        } else {
            output.token(number(amount));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(change.counter));
        output.text(if amount == 1 {
            " on this creature."
        } else {
            "s on this creature."
        });
    } else {
        let [continuous] = ability.programs.continuous.as_slice() else {
            return Err(error);
        };
        let continuous = catalog.program(*continuous).ok_or(error.clone())?;
        let StaticOperation::ModifyCapturedPowerToughness {
            target_capture,
            power_capture,
            toughness_capture,
        } = decode_static_operation(continuous).map_err(|_| error.clone())?
        else {
            return Err(error);
        };
        decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
        decoder.require_capture(target_capture, ValueType::Object)?;
        output.text("this creature gets ");
        append_power_toughness_modifier(
            &mut output,
            decoder.captured_number(power_capture)?,
            decoder.captured_number(toughness_capture)?,
        );
        output.text(" until end of turn.");
    }
    Ok(output.finish())
}

fn number(amount: i64) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    })
}
