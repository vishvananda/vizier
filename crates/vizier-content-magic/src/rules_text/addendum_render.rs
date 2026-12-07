//! Source-blind rendering of cast-timing guards and their ordinary effects.
use super::{RulesTextToken, decode::ProgramDecoder, token::RulesTextErrorKind};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, StaticOperation};
use vizier_rules::{Operation, Program, ProposalKind, QueryKind};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("addendum cast timing branch")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let [
        Operation::Query {
            out,
            kind: QueryKind::SpellCastDuringOwnMainPhase,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if !inputs.is_empty() || out != condition {
        return Err(invalid());
    }
    let normal = branch(program, else_operations);
    let enhanced = branch(program, then_operations);
    let normal_decoder = ProgramDecoder::new(&normal)?;
    let enhanced_decoder = ProgramDecoder::new(&enhanced)?;
    let mut copied = catalog.clone();
    copied.programs[id.index() as usize] = normal.clone();
    let mut ordinary = ability.clone();
    ordinary.programs.continuous.retain(|id| {
        matches!(
            catalog
                .program(*id)
                .and_then(|p| crate::decode_static_operation(p).ok()),
            Some(StaticOperation::ModifyCapturedPowerToughness { .. })
        )
    });
    let mut output = ordinary_tokens(&copied, face, &ordinary, &normal_decoder)?;
    output.push(RulesTextToken::Text(
        "\nAddendum — If you cast this spell during your main phase, ".into(),
    ));
    copied.programs[id.index() as usize] = enhanced.clone();
    let scry_length = then_operations.len().checked_sub(2).ok_or_else(invalid)?;
    let scry = branch(program, &then_operations[..scry_length]);
    let scry_count = ProgramDecoder::new(&scry).and_then(|decoder| decoder.scry_count(false));
    let mut rider = if let Ok(count) = scry_count {
        let mut tokens = vec![RulesTextToken::Text(format!("instead scry {count}, then "))];
        copied.programs[id.index() as usize] = branch(program, &then_operations[scry_length..]);
        let mut draw = super::numeric_render::render_draw(&copied, face, ability, false)?;
        lowercase(&mut draw)?;
        tokens.extend(draw);
        tokens
    } else if let Some((target, capture)) = ability
        .programs
        .continuous
        .iter()
        .filter_map(|id| catalog.program(*id))
        .filter_map(|p| crate::decode_static_operation(p).ok())
        .find_map(|op| {
            if let StaticOperation::GrantCapturedKeyword {
                target_capture,
                keyword_capture,
            } = op
            {
                Some((target_capture, keyword_capture))
            } else {
                None
            }
        })
    {
        enhanced_decoder.require_capture(target, vizier_rules::ValueType::Target)?;
        let keyword = enhanced_decoder.captured_keyword(capture)?;
        let keyword = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or_else(invalid)?;
        let mut tokens = super::fragments::TokenBuilder::default();
        tokens.text("that creature gains ");
        tokens.token(RulesTextToken::Keyword(keyword, super::TermCase::Lowercase));
        super::decode::append_duration_suffix(
            &mut tokens,
            &enhanced_decoder.continuous_effect_duration()?,
        )?;
        tokens.finish()
    } else {
        let length = else_operations.len();
        let prefix = branch(program, then_operations.get(..length).ok_or_else(invalid)?);
        copied.programs[id.index() as usize] = prefix.clone();
        let prefix_tokens =
            ordinary_tokens(&copied, face, &ordinary, &ProgramDecoder::new(&prefix)?)?;
        if prefix_tokens.as_slice() != &output[..output.len() - 1] {
            return Err(invalid());
        }
        let rider = branch(program, then_operations.get(length..).ok_or_else(invalid)?);
        copied.programs[id.index() as usize] = rider.clone();
        ordinary_tokens(&copied, face, &ordinary, &ProgramDecoder::new(&rider)?)?
    };
    lowercase(&mut rider)?;
    output.extend(rider);
    Ok(output)
}

fn ordinary_tokens(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if decoder.zone_move_target().is_ok() {
        super::action_render::render_zone_move(catalog, face, ability)
    } else if !ability.programs.continuous.is_empty() {
        super::action_render::render_pump(catalog, face, ability)
    } else if decoder.proposal(ProposalKind::Draw).is_ok() {
        super::numeric_render::render_draw(catalog, face, ability, false)
    } else if decoder.proposal(ProposalKind::LifeChange).is_ok() {
        super::numeric_render::render_life_gain(catalog, face, ability, false)
    } else {
        Err(invalid())
    }
}

fn lowercase(tokens: &mut [RulesTextToken]) -> Result<(), RulesTextErrorKind> {
    match tokens.first_mut() {
        Some(RulesTextToken::Text(text)) => text
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase(),
        Some(RulesTextToken::PlayerReference(_, case)) => *case = super::TermCase::Lowercase,
        Some(_) | None => {}
    }
    Ok(())
}

fn branch(original: &Program, operations: &[Operation]) -> Program {
    let mut program = original.clone();
    program.operations = operations.to_vec();
    program.operations.push(Operation::Return);
    program.parameters.retain(|parameter| {
        operations.iter().any(|op| match op {
            Operation::ValidateTarget { target, .. } => target == parameter,
            Operation::ResolveRegion { owner, .. } => owner.as_ref() == Some(parameter),
            Operation::ProposeEvent { inputs, .. }
            | Operation::ApplyAction { inputs, .. }
            | Operation::Query { inputs, .. } => inputs.contains(parameter),
            Operation::Capture { value, .. } => value == parameter,
            _ => false,
        })
    });
    program
}
