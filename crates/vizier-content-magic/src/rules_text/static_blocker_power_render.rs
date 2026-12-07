use crate::{AbilitySource, DefinitionCatalog};

use super::fragments::{TokenBuilder, object_subject};
use super::token::{NumberStyle, NumberToken, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    maximum_power: i64,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't be blocked by creatures with power ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(maximum_power),
        style: NumberStyle::Digits,
    }));
    output.text(" or less.");
    output.finish()
}

pub(super) fn lower_power() -> Vec<RulesTextToken> {
    vec![RulesTextToken::Text(
        "Creatures with power less than this creature's power can't block it.".to_owned(),
    )]
}
