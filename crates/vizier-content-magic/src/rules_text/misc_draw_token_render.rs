use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{Operation, ProposalKind, ValueType};

use super::RulesTextRenderer;
use super::fragments::{TokenBuilder, append_spell_additional_costs};
use super::misc_render::{TokenQuantity, append_token_creation, resolution_program};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_token_creation_with_treasure_reminder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let rendered = super::misc_render::render_token_creation(catalog, face, ability)?;
    append_treasure_reminder(catalog, face, ability, rendered, false)
}

pub(super) fn render_draw_then_token_with_treasure_reminder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_draw_then_token(catalog, face, ability, DrawThenTokenContext::TreasureSpell)
}

pub(super) fn append_treasure_reminder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mut rendered: Vec<RulesTextToken>,
    plural: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Treasure token",
        ));
    };
    let token = catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered Treasure token",
        ))?;
    let report = RulesTextRenderer::for_embedded_token(catalog, face)?.render_current(
        token.name,
        &token.abilities,
        &[],
        &[],
    );
    if let Some(error) = report.errors.into_iter().next() {
        return Err(error.kind);
    }
    let [block] = report.blocks.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Treasure ability",
        ));
    };
    let prefix = if plural {
        " (They're artifacts with \""
    } else {
        " (It's an artifact with \""
    };
    rendered.push(RulesTextToken::Text(prefix.to_owned()));
    rendered.extend(block.tokens.iter().cloned().map(|token| match token {
        RulesTextToken::CardName(name) => RulesTextToken::LiteralCardName(name),
        token => token,
    }));
    rendered.push(RulesTextToken::Text("\")".to_owned()));
    Ok(rendered)
}

pub(super) fn render_draw_then_token_creation(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_draw_then_token(
        catalog,
        face,
        ability,
        DrawThenTokenContext::ModalInstruction,
    )
}

pub(super) fn render_draw_then_token_spell(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_draw_then_token(catalog, face, ability, DrawThenTokenContext::Spell)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DrawThenTokenContext {
    ModalInstruction,
    Spell,
    TreasureSpell,
}

fn render_draw_then_token(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    context: DrawThenTokenContext,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let [definition, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "token definition and controller",
        ));
    };
    let [
        Operation::ConstInt {
            out: draw_register,
            value: draw_count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw_inputs,
        },
        Operation::ConstInt {
            out: token_register,
            value: token_count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: token_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "draw then create token",
        ));
    };
    if definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
        || draw_inputs.as_slice() != [*controller, *draw_register]
        || token_inputs.as_slice() != [*definition, *controller, *token_register]
        || *draw_count < 1
        || *token_count < 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "ordered draw and token operands",
        ));
    }
    let [token_id] = ability.token_definitions.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one token definition",
        ));
    };
    let token = catalog
        .token(*token_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("registered token"))?;
    let mut output = TokenBuilder::default();
    if context != DrawThenTokenContext::ModalInstruction {
        append_spell_additional_costs(catalog, &mut output, ability)?;
    }
    output.text("Draw ");
    if *draw_count == 1 {
        output.text("a card. ");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(*draw_count),
            style: NumberStyle::Word,
        }));
        output.text(" cards. ");
    }
    if super::food_render::food_token(catalog, ability).is_ok() {
        output.extend(super::food_render::creation_tokens(*token_count, true)?);
    } else if append_token_creation(
        &mut output,
        catalog,
        face,
        TokenQuantity::Fixed(*token_count),
        token,
        true,
        true,
    )? {
        output.text(".");
    }
    let rendered = output.finish();
    if context == DrawThenTokenContext::TreasureSpell {
        append_treasure_reminder(catalog, face, ability, rendered, *token_count > 1)
    } else {
        Ok(rendered)
    }
}
