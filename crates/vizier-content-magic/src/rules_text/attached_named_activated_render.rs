//! Render a named attached creature rewrite with its granted activated ability.
use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};
use crate::{
    AbilityDefId, AbilityKind, CardTypeChangeMode, DefinitionCatalog, PermanentType,
    StaticObjectRelation, StaticOperation, card_name_by_semantic_hash, decode_static_operations,
};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let mut selector = None;
    let mut owner = None;
    let mut operations = Vec::new();
    for id in ids {
        let ability = catalog
            .ability(*id)
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        if ability.kind != AbilityKind::Static || ability.static_contributions.len() != 1 {
            return Ok(None);
        }
        if owner.is_some_and(|current| current != ability.owner) {
            return Ok(None);
        }
        owner = Some(ability.owner);
        let contribution = &ability.static_contributions[0];
        if contribution.condition.is_some()
            || selector.is_some_and(|current| current != &contribution.selector)
        {
            return Ok(None);
        }
        selector = Some(&contribution.selector);
        let Some(program) = catalog.program(contribution.program) else {
            return Ok(None);
        };
        let Ok(decoded) = decode_static_operations(program) else {
            return Ok(None);
        };
        operations.extend(decoded);
    }
    let Some(selector) = selector else {
        return Ok(None);
    };
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return Ok(None);
    }

    let mut removed_abilities = false;
    let mut granted_ordinal = None;
    operations.retain(|operation| match operation {
        StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: false,
        } if !removed_abilities => {
            removed_abilities = true;
            false
        }
        StaticOperation::GrantAbility {
            independent: false,
            ordinal,
            only_if_no_rampage: false,
        } if granted_ordinal.is_none() => {
            granted_ordinal = Some(*ordinal);
            false
        }
        _ => true,
    });
    let (Some(owner), Some(granted_ordinal)) = (owner, granted_ordinal) else {
        return Ok(None);
    };
    if !removed_abilities {
        return Ok(None);
    }

    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
        },
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        StaticOperation::SetCardName(name_hash),
    ] = operations.as_slice()
    else {
        return Ok(None);
    };
    if card_types != &[Some(PermanentType::Creature), None, None, None] {
        return Ok(None);
    }
    let Some((name, _)) = card_name_by_semantic_hash(catalog, *name_hash) else {
        return Ok(None);
    };
    let Some(granted) = catalog
        .abilities
        .iter()
        .find(|ability| ability.owner == owner && ability.ordinal == granted_ordinal)
    else {
        return Ok(None);
    };
    let mut granted_text = renderer.render_ability(granted)?.tokens;
    let Some(RulesTextToken::Text(ending)) = granted_text.pop() else {
        return Ok(None);
    };
    let Some(ending) = ending.strip_suffix('.') else {
        return Ok(None);
    };
    if !ending.is_empty() {
        granted_text.push(RulesTextToken::Text(ending.to_owned()));
    }
    let (mut tokens, singular) =
        super::static_render::static_subject(catalog, Some(selector), true)?;
    if !singular {
        return Ok(None);
    }
    tokens.push(RulesTextToken::Text(format!(
        " loses all abilities and is a {subtype} with base power and toughness {power}/{toughness} and \""
    )));
    tokens.extend(granted_text);
    tokens.push(RulesTextToken::Text("\" named ".to_owned()));
    tokens.push(RulesTextToken::LiteralCardName(name));
    tokens.push(RulesTextToken::Text(
        ". (It loses all other creature types and names.)".to_owned(),
    ));
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
