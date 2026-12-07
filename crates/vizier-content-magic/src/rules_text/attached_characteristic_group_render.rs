//! Compose independent typed contributions belonging to one attached effect.
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefId, AbilityKind, CardTypeChangeMode, DefinitionCatalog, GrantedKeyword,
    PermanentType, StaticObjectRelation, StaticOperation, card_name_by_semantic_hash,
    decode_static_operations,
};

pub(super) fn render(
    renderer: &super::RulesTextRenderer<'_>,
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
        if owner.is_some_and(|owner| owner != ability.owner) {
            return Ok(None);
        }
        owner = Some(ability.owner);
        let contribution = &ability.static_contributions[0];
        if contribution.condition.is_some() {
            return Ok(None);
        }
        if selector.is_some_and(|selector| selector != &contribution.selector) {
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
    if let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        StaticOperation::GrantAbility {
            only_if_no_rampage: false,
            independent: false,
            ..
        },
    ] = operations.as_slice()
        && let [_, grant] = ids
        && catalog
            .registries
            .card_types
            .id_for("Creature")
            .is_some_and(|kind| selector.permanent_types == [kind])
    {
        let ability = catalog
            .ability(*grant)
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        return Ok(Some(RulesTextBlock {
            source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
            tokens: renderer
                .render_granted_ability_with_pump(ability, Some((*power, *toughness)))?,
        }));
    }
    if let Some(block) = pump_and_grant(renderer, catalog, ids, selector, &operations)? {
        return Ok(Some(block));
    }
    let mut removal = false;
    let mut defender = false;
    operations.retain(|operation| match operation {
        StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves: false,
        } if !removal => {
            removal = true;
            false
        }
        StaticOperation::GrantSelectedKeyword(GrantedKeyword::Defender) if !defender => {
            defender = true;
            false
        }
        _ => true,
    });
    if !removal {
        return Ok(None);
    }
    let (subject, singular) = super::static_render::static_subject(catalog, Some(selector), true)?;
    if !singular {
        return Ok(None);
    }
    let mut tokens = subject;
    match operations.as_slice() {
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype: Some(subtype),
                type_change: CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            },
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
        ] if card_types == &[Some(PermanentType::Creature), None, None, None] => {
            let ending = if defender {
                ". It has defender and loses all other abilities."
            } else {
                " and loses all abilities."
            };
            tokens.push(RulesTextToken::Text(format!(
                " is a {subtype} with base power and toughness {power}/{toughness}{ending}"
            )));
        }
        [StaticOperation::SetConstantBasePowerToughness { power, toughness }] if defender => {
            tokens.push(RulesTextToken::Text(format!(" has base power and toughness {power}/{toughness}, has defender, and loses all other abilities.")));
        }
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types,
                subtype: Some(subtype),
                type_change: CardTypeChangeMode::Replace,
            },
            StaticOperation::SetColorSet(colors),
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
            StaticOperation::SetCardName(hash),
        ] if !defender && card_types == &[Some(PermanentType::Creature), None, None, None] => {
            let Some(colors) =
                super::static_selected_render::characteristic_render::aura::color_words(*colors)
            else {
                return Ok(None);
            };
            let Some((name, _)) = card_name_by_semantic_hash(catalog, *hash) else {
                return Ok(None);
            };
            tokens.push(RulesTextToken::Text(format!(" loses all abilities and is a {colors} {subtype} creature with base power and toughness {power}/{toughness} named ")));
            tokens.push(RulesTextToken::LiteralCardName(name));
            tokens.push(RulesTextToken::Text(".".to_owned()));
        }
        _ => return Ok(None),
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}

/// Render the typed constituents as one clause, reusing the canonical grant
/// renderer so its source-subject substitution and activation text stay owned.
fn pump_and_grant(
    renderer: &super::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    selector: &crate::StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [power_toughness, grant] = ids else {
        return Ok(None);
    };
    let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        StaticOperation::GrantAbility {
            independent: false,
            only_if_no_rampage: false,
            ..
        },
    ] = operations
    else {
        return Ok(None);
    };
    let first = catalog
        .ability(*power_toughness)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let grant = catalog
        .ability(*grant)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    if first.ordinal != grant.ordinal {
        return Ok(None);
    }
    let (mut subject, singular) =
        super::static_render::static_subject(catalog, Some(selector), true)?;
    if !singular {
        return Ok(None);
    }
    let granted = renderer.render_granted_ability_tokens(grant)?;
    let Some([RulesTextToken::Text(prefix), rest @ ..]) = granted.strip_prefix(subject.as_slice())
    else {
        return Ok(None);
    };
    if prefix != " has \"" {
        return Ok(None);
    }
    subject.push(RulesTextToken::Text(format!(
        " gets {power:+}/{toughness:+} and has \""
    )));
    subject.extend_from_slice(rest);
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: subject,
    }))
}
