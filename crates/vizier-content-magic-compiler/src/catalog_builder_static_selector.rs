fn static_selector_definition(
    registries: &SemanticRegistries,
    selector: &StaticPermanentSelector,
) -> Result<StaticSelectorDefinition, CatalogError> {
    Ok(StaticSelectorDefinition {
        permanent_types: card_type_ids(registries, &selector.permanent_types)?,
        type_match: selector.type_match,
        excluded_permanent_types: card_type_ids(registries, &selector.excluded_permanent_types)?,
        subtypes: selector
            .subtypes
            .iter()
            .map(|subtype| registry_id(&registries.subtypes, subtype))
            .collect::<Result<Vec<_>, _>>()?,
        supertype: selector
            .supertype
            .map(|supertype| registry_id(&registries.supertypes, supertype.oracle_name()))
            .transpose()?,
        color: selector.color,
        color_negated: selector.color_negated,
        controller: selector.controller,
        tapped: selector.tapped,
        source_tapped: selector.source_tapped,
        object_filter: selector.object_filter,
        attacking: selector.attacking,
        blocking: selector.blocking,
        object_relation: selector.object_relation,
        predicate: programs::selection_predicate(registries, selector.predicate.as_deref())?
            .map(Box::new),
    })
}

fn static_selector_definition_deferred(
    registries: &SemanticRegistries,
    selector: &StaticPermanentSelector,
) -> Result<StaticSelectorDefinition, CatalogError> {
    let deferred = selector.predicate.as_deref().is_some_and(|spec| {
        spec.inputs
            .iter()
            .any(|input| matches!(input, crate::TargetSpecPredicateInput::Counted(_)))
    });
    if !deferred {
        return static_selector_definition(registries, selector);
    }
    let mut plain = selector.clone();
    plain.predicate = None;
    static_selector_definition(registries, &plain)
}
