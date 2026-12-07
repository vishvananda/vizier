use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextToken, TermCase};
use crate::{
    CardTypeChangeMode, DefinitionCatalog, GrantedKeyword, ManaColor, PermanentType,
    StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let land = catalog.registries.card_types.id_for("Land")?;
    if selector.object_relation != StaticObjectRelation::AttachedToSource
        || selector.permanent_types != [land]
    {
        return None;
    }
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        StaticOperation::SetColorSet(color_bits),
        StaticOperation::GrantSelectedKeyword(GrantedKeyword::Haste),
    ] = operations
    else {
        return None;
    };
    let color = ManaColor::from_runtime_bit(*color_bits)?;
    let mut output = TokenBuilder::default();
    output.text(format!("Enchanted land is a {power}/{toughness} "));
    output.token(RulesTextToken::Color(color, TermCase::Lowercase));
    output.text(" ");
    output.token(RulesTextToken::Subtype(
        catalog.registries.subtypes.id_for(subtype)?,
        TermCase::Canonical,
    ));
    output.text(" creature with ");
    output.token(RulesTextToken::Keyword(
        catalog.registries.keywords.id_for("Haste")?,
        TermCase::Lowercase,
    ));
    output.text(". It's still a land.");
    Some(output.finish())
}
