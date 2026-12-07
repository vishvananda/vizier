use super::{
    NumberStyle, RulesTextErrorKind, RulesTextToken, TermCase,
    fragments::{TokenBuilder, number},
};
use crate::{
    DefinitionCatalog, PermanentSetCondition, PermanentSetController, PermanentSetPredicate,
    PermanentSetQuantifier,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let PermanentSetQuantifier::CountAtLeast(count) = condition.quantifier else {
        return None;
    };
    Some(render_count(catalog, condition, count))
}

fn render_count(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
    count: u32,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("controlled permanent count");
    let [card_type] = condition.predicate.card_types.as_slice() else {
        return Err(invalid);
    };
    let expected = PermanentSetPredicate {
        card_types: vec![*card_type],
        controller: Some(PermanentSetController::SourceController),
        ..PermanentSetPredicate::default()
    };
    if condition.negated
        || count < 2
        || condition.predicate != expected
        || catalog.registries.card_types.get(*card_type).is_none()
    {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("you control ");
    output.token(number(i64::from(count), NumberStyle::Word));
    output.text(" or more ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("s");
    Ok(output.finish())
}
