use super::super::render::resolution::granted_source::replace_source_subject as rewrite_source_subjects;
use super::super::{RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::{
    AbilityDefinition, DefinitionCatalog, StaticObjectRelation, StaticOperation,
    StaticSelectorDefinition,
};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    selector: Option<&StaticSelectorDefinition>,
    operations: &[StaticOperation],
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let (card_types, subtype, ordinal, explicitly_colorless) = match operations {
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype,
                type_change: crate::CardTypeChangeMode::Replace,
            },
            StaticOperation::SetColorSet(0),
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            },
            StaticOperation::GrantAbility {
                ordinal,
                only_if_no_rampage: false,
                independent: false,
            },
        ] => (card_types, subtype, ordinal, true),
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype,
                type_change: crate::CardTypeChangeMode::Replace,
            },
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            },
            StaticOperation::GrantAbility {
                ordinal,
                only_if_no_rampage: false,
                independent: false,
            },
        ] => (card_types, subtype, ordinal, false),
        _ => return None,
    };
    if selector?.object_relation != StaticObjectRelation::AttachedToSource {
        return None;
    }
    Some((|| {
        let types = card_types.iter().flatten().copied().collect::<Vec<_>>();
        let [kind] = types.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "transformation card type",
            ));
        };
        let granted = catalog
            .abilities
            .iter()
            .find(|nested| nested.owner == ability.owner && nested.ordinal == *ordinal)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "transformation granted ability",
            ))?;
        let mut tokens = renderer.render_ability(granted)?.tokens;
        let source = renderer
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        if let Some(source_type) =
            super::super::fragments::object_subject_card_type(catalog, source)
        {
            let target_type = catalog
                .registries
                .card_types
                .id_for(kind.oracle_name())
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "transformation card type registry",
                ))?;
            rewrite_source_subjects(
                &mut tokens,
                source_type,
                Some(target_type),
                catalog.registries.subtypes.id_for("Aura"),
            );
        }
        // The quoted ability is a sentence fragment in this combined clause.
        if let Some(RulesTextToken::Text(text)) = tokens.last_mut()
            && text.ends_with('.')
        {
            text.pop();
        }
        let transformed_type = match subtype {
            Some(subtype) => format!("{subtype} {}", kind.oracle_name().to_lowercase()),
            None => kind.oracle_name().to_lowercase(),
        };
        let color_prefix = if explicitly_colorless {
            "colorless "
        } else {
            ""
        };
        let mut output = vec![RulesTextToken::Text(format!(
            "Enchanted permanent is a {color_prefix}{transformed_type} with \""
        ))];
        output.extend(tokens);
        let ending = if subtype.is_none() {
            "\" and loses all other card types and abilities."
        } else if explicitly_colorless {
            "\" and loses all other abilities."
        } else {
            ",\" and it loses all other abilities."
        };
        output.push(RulesTextToken::Text(ending.to_owned()));
        Ok(output)
    })())
}

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    tests::quoted_source_remapping_preserves_target_card_types();
}

#[cfg(test)]
mod tests {
    use super::super::super::token::TermCase;
    use super::*;

    pub(super) fn quoted_source_remapping_preserves_target_card_types() {
        let enchantment = crate::CardTypeId::from_index(0);
        let artifact = crate::CardTypeId::from_index(1);
        let aura = crate::SubtypeId::from_index(0);
        let mut tokens = vec![
            RulesTextToken::Text("Sacrifice this ".to_owned()),
            RulesTextToken::Subtype(aura, TermCase::Lowercase),
            RulesTextToken::Text(": Destroy target ".to_owned()),
            RulesTextToken::CardType(enchantment, TermCase::Lowercase),
        ];
        rewrite_source_subjects(&mut tokens, enchantment, Some(artifact), Some(aura));
        assert!(matches!(tokens[1], RulesTextToken::CardType(id, _) if id == artifact));
        assert!(matches!(tokens[3], RulesTextToken::CardType(id, _) if id == enchantment));
    }
}
