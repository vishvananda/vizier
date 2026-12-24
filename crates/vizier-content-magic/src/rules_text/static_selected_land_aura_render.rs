//! Land animation and destruction replacement clauses from typed contributions.
use super::super::{
    fragments::TokenBuilder,
    token::{RulesTextToken, TermCase},
};
use crate::{
    CardTypeChangeMode, DefinitionCatalog, PermanentType, StaticControllerScope,
    StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let land = catalog.registries.card_types.id_for("Land")?;
    if selector
        != &(StaticSelectorDefinition {
            permanent_types: vec![land],
            type_match: crate::StaticTypeMatch::Any,
            excluded_permanent_types: Vec::new(),
            subtypes: Vec::new(),
            supertype: None,
            color: None,
            color_negated: false,
            controller: StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            object_filter: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::AttachedToSource,
            predicate: None,
        })
    {
        return None;
    }
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        },
        StaticOperation::SetColorSet(colors),
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        keywords @ ..,
    ] = operations
    else {
        return None;
    };
    if keywords.is_empty() {
        return None;
    }
    let colors = super::characteristic_render::aura::color_words(*colors)?;
    let mut out = TokenBuilder::default();
    out.text(format!("Enchanted land is a {power}/{toughness} {colors} "));
    out.token(RulesTextToken::Subtype(
        catalog.registries.subtypes.id_for(subtype)?,
        TermCase::Canonical,
    ));
    out.text(" creature with ");
    for (index, operation) in keywords.iter().enumerate() {
        let StaticOperation::GrantSelectedKeyword(keyword) = operation else {
            return None;
        };
        if index > 0 {
            out.text(if index + 1 == keywords.len() {
                " and "
            } else {
                ", "
            });
        }
        out.token(RulesTextToken::Keyword(
            catalog.registries.keywords.id_for(keyword.oracle_name())?,
            TermCase::Lowercase,
        ));
    }
    out.text(". It's still a land.");
    Some(out.finish())
}
