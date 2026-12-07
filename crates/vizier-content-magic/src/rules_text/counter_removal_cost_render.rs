use super::RulesTextErrorKind;
use crate::{CounterKind, DefinitionCatalog, TargetPredicate};

pub(super) fn text(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
    counter: CounterKind,
    minimum: u16,
) -> Result<String, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("distributed counter cost");
    let TargetPredicate::SourceControllerPermanentTypes(kinds) = predicate else {
        return Err(invalid());
    };
    if minimum != 1 || kinds.is_empty() {
        return Err(invalid());
    }
    let words = kinds
        .iter()
        .map(|kind| {
            catalog
                .registries
                .card_types
                .get(*kind)
                .map(|entry| format!("{}s", entry.external_id.to_lowercase()))
                .ok_or_else(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(format!(
        "Remove one or more {} counters from among {} you control",
        counter.source_name(),
        words.join(" or ")
    ))
}

pub(super) fn source_requires_noun() -> crate::RulesTextErrorKind {
    crate::RulesTextErrorKind::InvalidProgramShape("source counter cost requires its source noun")
}

pub(super) fn append(
    catalog: &crate::DefinitionCatalog,
    output: &mut super::TokenBuilder,
    cost: &crate::AdditionalCostDefinition,
) -> Result<(), RulesTextErrorKind> {
    let crate::AdditionalCostDefinition::RemoveCounters {
        predicate,
        counter,
        minimum,
    } = cost
    else {
        return Err(source_requires_noun());
    };
    output.text(text(catalog, predicate, *counter, *minimum)?);
    Ok(())
}
