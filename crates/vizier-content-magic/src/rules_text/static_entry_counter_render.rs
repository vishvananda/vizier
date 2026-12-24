//! Entry-counter variants share the ordinary source and counter vocabulary.
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilitySource, CounterKind, DefinitionCatalog, NumberExpr, NumberVariable, StaticOperation,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    operation: &StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (counter, count) = match operation {
        StaticOperation::EntersWithCounters { counter, count } => {
            (*counter, NumberExpr::Constant(i64::from(*count)))
        }
        StaticOperation::EntersWithVariableCounters { counter } => {
            (*counter, NumberExpr::Variable(NumberVariable::ChosenX))
        }
        StaticOperation::EntersWithCountersByCount { counter, .. } => {
            return Ok(render_counted(catalog, face, *counter));
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "entry counter operation",
            ));
        }
    };
    Ok(super::render_entry_counters(catalog, face, counter, &count))
}

/// The count program has no printed words of its own.
fn render_counted(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    counter: CounterKind,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" enters with ");
    output.text(counter.source_article());
    output.token(RulesTextToken::Counter(counter));
    output.text(" on it for each one it counts.");
    output.finish()
}
