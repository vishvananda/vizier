use super::super::{RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticObjectRelation, StaticOperation,
};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("attached granted characteristics operation");
    let [contribution] = ability.static_contributions.as_slice() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let expected = crate::StaticSelectorDefinition {
        permanent_types: vec![creature],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: crate::StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::AttachedToSource,
        predicate: None,
    };
    if contribution.selector != expected || contribution.condition.is_some() {
        return Err(invalid());
    }
    let program = catalog.program(contribution.program).ok_or_else(invalid)?;
    let operations = crate::decode_static_operations(program).map_err(|_| invalid())?;
    let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        keywords @ ..,
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [None, None, None, None],
            subtype: Some(subtype),
            type_change: crate::CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::GrantAbility {
            ordinal,
            only_if_no_rampage: false,
            independent: false,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };

    if keywords.is_empty()
        || keywords
            .iter()
            .any(|op| !matches!(op, StaticOperation::GrantSelectedKeyword(_)))
    {
        return Err(invalid());
    }
    let granted = catalog
        .abilities
        .iter()
        .find(|candidate| candidate.owner == ability.owner && candidate.ordinal == *ordinal)
        .ok_or_else(invalid)?;
    let mut granted_tokens = renderer.render_ability(granted)?.tokens;
    if let (Some(source_type), Some(creature_type)) = (
        super::super::fragments::object_subject_card_type(catalog, face),
        catalog.registries.card_types.id_for("Creature"),
    ) {
        super::super::render::resolution::granted_source::replace_source_subject(
            &mut granted_tokens,
            source_type,
            Some(creature_type),
            catalog.registries.subtypes.id_for("Aura"),
        );
    }
    let mut tokens = vec![RulesTextToken::Text(format!(
        "Enchanted creature gets {power:+}/{toughness:+} and has "
    ))];
    for (index, operation) in keywords.iter().enumerate() {
        let StaticOperation::GrantSelectedKeyword(keyword) = operation else {
            return Err(invalid());
        };
        if index > 0 {
            tokens.push(RulesTextToken::Text(", ".into()));
        }
        let id = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or_else(invalid)?;
        tokens.push(RulesTextToken::Keyword(
            id,
            super::super::TermCase::Lowercase,
        ));
    }
    tokens.push(RulesTextToken::Text(", and \"".into()));
    tokens.extend(granted_tokens);
    tokens.push(RulesTextToken::Text("\" It's a ".into()));
    let subtype = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or_else(invalid)?;
    tokens.push(RulesTextToken::Subtype(
        subtype,
        super::super::TermCase::Canonical,
    ));
    tokens.push(RulesTextToken::Text(
        " in addition to its other types.".into(),
    ));
    Ok(tokens)
}
