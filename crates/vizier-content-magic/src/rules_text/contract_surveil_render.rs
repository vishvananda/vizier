use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberStyle, NumberToken, ProgramDecoder,
    RulesTextErrorKind, RulesTextToken, TokenBuilder, append_activation,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let count = decoder.surveil_count()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        append_activation(&mut output, catalog, face, ability)?;
    }
    output.text("Surveil ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Digits,
    }));
    output.text(".");
    Ok(output.finish())
}
