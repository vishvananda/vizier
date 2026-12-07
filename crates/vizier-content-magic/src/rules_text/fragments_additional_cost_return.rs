//! Render the ordinary return-permanents announcement cost.
use super::{
    DefinitionCatalog, NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken,
    TargetPredicate, TokenBuilder, target_phrase,
};
pub(super) fn append(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    predicate: &TargetPredicate,
    count: &crate::NumberExpr,
) -> Result<(), RulesTextErrorKind> {
    output.text("Return ");
    let single = *count == crate::NumberExpr::Constant(1);
    if single {
        output.text(super::indefinite_article(catalog, predicate).trim_end());
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: count.clone(),
            style: if matches!(count, crate::NumberExpr::Constant(_)) {
                NumberStyle::Word
            } else {
                NumberStyle::Digits
            },
        }));
    }
    output.text(" ");
    if let Some(phrase) = super::land_subtype::phrase(catalog, predicate) {
        output.extend(phrase);
    } else {
        output.extend(target_phrase(
            catalog,
            &crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: predicate.clone(),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            },
        )?);
    }
    output.text(if single {
        " you control to its owner's hand"
    } else {
        "s you control to their owner's hand"
    });

    Ok(())
}
