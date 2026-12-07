//! Compose an attached modifier or combat prohibition with its independently typed ability grant.
use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken,
};
use crate::{
    AbilityDefId, AbilityKind, DefinitionCatalog, StaticObjectRelation, StaticOperation,
    decode_static_operation, decode_static_operations,
};

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let [stats, grant] = ids else {
        return Ok(None);
    };
    let Some(stats) = catalog.ability(*stats) else {
        return Ok(None);
    };
    let Some(grant) = catalog.ability(*grant) else {
        return Ok(None);
    };
    if stats.kind != AbilityKind::Static
        || grant.kind != AbilityKind::Static
        || stats.owner != grant.owner
    {
        return Ok(None);
    }
    let ([stats_effect], [grant_effect]) = (
        stats.static_contributions.as_slice(),
        grant.static_contributions.as_slice(),
    ) else {
        return Ok(None);
    };
    if stats_effect.condition.is_some()
        || grant_effect.condition.is_some()
        || stats_effect.selector != grant_effect.selector
        || stats_effect.selector.object_relation != StaticObjectRelation::AttachedToSource
    {
        return Ok(None);
    }
    let Some(stats_program) = catalog.program(stats_effect.program) else {
        return Ok(None);
    };
    let Some(grant_program) = catalog.program(grant_effect.program) else {
        return Ok(None);
    };
    let prefix = match decode_static_operations(stats_program) {
        Ok(operations) => match operations.as_slice() {
            [
                StaticOperation::ModifyPowerToughness {
                    power,
                    toughness,
                    keyword,
                },
            ] => {
                if *power == 0 && *toughness == 0 && keyword.is_some() {
                    return Ok(None);
                }
                let suffix = keyword
                    .map(|kind| format!("{} and ", kind.oracle_name().to_lowercase()))
                    .unwrap_or_default();
                format!(" gets {power:+}/{toughness:+} and has {suffix}\"")
            }
            [StaticOperation::CantAttack, StaticOperation::CantBlock] => {
                " can't attack or block and has \"".to_owned()
            }
            _ => return Ok(None),
        },
        Err(_) => return Ok(None),
    };
    let Ok(StaticOperation::GrantAbility {
        ordinal,
        independent: false,
        only_if_no_rampage: false,
    }) = decode_static_operation(grant_program)
    else {
        return Ok(None);
    };
    let granted = catalog
        .abilities
        .iter()
        .find(|ability| ability.owner == grant.owner && ability.ordinal == ordinal)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let face = renderer
        .ability_source(grant.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let (mut tokens, singular) =
        super::static_render::static_subject(catalog, Some(&stats_effect.selector), true)?;
    if !singular {
        return Ok(None);
    }
    tokens.push(RulesTextToken::Text(prefix));

    tokens.extend(renderer.render_granted_body(face, &grant_effect.selector, granted)?);
    tokens.push(RulesTextToken::Text("\"".to_owned()));
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens,
    }))
}
