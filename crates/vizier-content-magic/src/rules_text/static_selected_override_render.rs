use crate::{
    CardTypeChangeMode, DefinitionCatalog, ManaColor, PermanentType, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition,
};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
    ability: &crate::AbilityDefinition,
) -> Option<Vec<RulesTextToken>> {
    if !is_attached_selector(catalog, selector) {
        return None;
    }
    let (mut removes_abilities, mut type_change, mut color, mut base_power_toughness) =
        (false, None, None, None);
    for operation in operations {
        match operation {
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            } if !removes_abilities => removes_abilities = true,
            StaticOperation::ChangeSelectedCardTypes {
                card_types: [Some(PermanentType::Creature), None, None, None],
                subtype: Some(subtype),
                type_change:
                    CardTypeChangeMode::Replace
                    | CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            } if type_change.replace(*subtype).is_none() => {}
            StaticOperation::SetColorSet(mask) if color.replace(*mask).is_none() => {}
            StaticOperation::SetConstantBasePowerToughness { power, toughness }
                if base_power_toughness.replace((*power, *toughness)).is_none() => {}
            _ => return None,
        }
    }
    let (Some((power, toughness)), true) = (base_power_toughness, removes_abilities) else {
        return None;
    };
    if type_change.is_none() && color.is_some() {
        return None;
    }

    let mut output = TokenBuilder::default();
    output.text("Enchanted creature loses all abilities");
    if let Some(subtype) = type_change {
        let subtype = catalog.registries.subtypes.id_for(subtype)?;
        output.text(" and is a ");
        if let Some(color) = color.and_then(single_color) {
            output.token(RulesTextToken::Color(color, TermCase::Lowercase));
            output.text(" ");
        } else if color.is_some() {
            return None;
        }
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        // Source metadata supplies the wording for both full type replacement
        // and the subtype-only form.
        if super::super::artifact_animation_render::mechanic_name(catalog, ability)
            != Some("continuous.attached_characteristic_override_implicit_creature")
        {
            let creature = catalog.registries.card_types.id_for("Creature")?;
            output.text(" ");
            output.token(RulesTextToken::CardType(creature, TermCase::Lowercase));
        }
        output.text(" with base power and toughness ");
    } else {
        output.text(" and has base power and toughness ");
    }
    output.text(format!("{power}/{toughness}."));
    Some(output.finish())
}

fn is_attached_selector(catalog: &DefinitionCatalog, selector: &StaticSelectorDefinition) -> bool {
    selector.permanent_types.as_slice()
        == catalog.registries.card_types.id_for("Creature").as_slice()
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.supertype.is_none()
        && selector.color.is_none()
        && !selector.color_negated
        && selector.controller == crate::StaticControllerScope::Any
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.object_relation == StaticObjectRelation::AttachedToSource
}

fn single_color(mask: u8) -> Option<ManaColor> {
    [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .into_iter()
    .find(|color| color.runtime_bit() == mask)
}
