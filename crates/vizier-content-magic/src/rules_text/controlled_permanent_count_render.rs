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
    let predicate = &condition.predicate;
    let expected = PermanentSetPredicate {
        card_types: predicate.card_types.clone(),
        required_subtypes: predicate.required_subtypes.clone(),
        exclude_source: predicate.exclude_source,
        controller: Some(PermanentSetController::SourceController),
        ..PermanentSetPredicate::default()
    };
    if count < 2
        || *predicate != expected
        || predicate.card_types.len() > 1
        || predicate.required_subtypes.len() > 1
    {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text(if condition.negated {
        "you control fewer than "
    } else {
        "you control "
    });
    output.token(number(i64::from(count), NumberStyle::Word));
    output.text(if condition.negated { " " } else { " or more " });
    if predicate.exclude_source {
        output.text("other ");
    }
    if let [subtype] = predicate.required_subtypes.as_slice() {
        catalog
            .registries
            .subtypes
            .get(*subtype)
            .ok_or_else(|| invalid.clone())?;
        output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        output.text(" ");
    }
    if let [ty] = predicate.card_types.as_slice() {
        catalog.registries.card_types.get(*ty).ok_or(invalid)?;
        output.token(RulesTextToken::CardType(*ty, TermCase::Lowercase));
        output.text("s");
    } else {
        output.text("permanents");
    }
    Ok(output.finish())
}
