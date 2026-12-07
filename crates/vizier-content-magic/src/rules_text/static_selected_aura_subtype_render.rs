use crate::{
    CardTypeChangeMode, DefinitionCatalog, PermanentType, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::super::{
    fragments::TokenBuilder,
    static_render::static_subject,
    token::{RulesTextToken, TermCase},
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return None;
    }
    let subtype = attached_subtype(operations)?;
    let subtype_id = catalog.registries.subtypes.id_for(subtype)?;
    let (subject, _) = static_subject(catalog, Some(selector), true).ok()?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(" is a ");
    output.token(RulesTextToken::Subtype(subtype_id, TermCase::Canonical));
    output.text(".");
    Some(output.finish())
}

fn attached_subtype(operations: &[StaticOperation]) -> Option<&str> {
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        },
    ] = operations
    else {
        return None;
    };
    (card_types == &[Some(PermanentType::Creature), None, None, None]).then_some(subtype)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn recognizes_a_single_attached_creature_subtype_change() {
        let operations = [StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some("Flagbearer"),
            type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        }];
        assert_eq!(attached_subtype(&operations), Some("Flagbearer"));
    }

    pub(crate) fn rejects_other_type_change_shapes() {
        let operations = [StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some("Flagbearer"),
            type_change: CardTypeChangeMode::Replace,
        }];
        assert_eq!(attached_subtype(&operations), None);
    }
}
