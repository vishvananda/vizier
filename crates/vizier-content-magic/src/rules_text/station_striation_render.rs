//! Reconstruct printed striations from their gated characteristic contributions.
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderer};
use crate::{AbilityDefId, AbilityDefinition, DefinitionCatalog, StaticOperation};

pub(super) fn render_group(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    let Some(first) = ids.first().and_then(|id| catalog.ability(*id)) else {
        return Ok(None);
    };
    if !catalog
        .registries
        .mechanics
        .get(first.mechanic)
        .is_some_and(|mechanic| mechanic.external_id.starts_with("station."))
    {
        return Ok(None);
    }
    let abilities = ids
        .iter()
        .map(|id| catalog.ability(*id))
        .collect::<Option<Vec<_>>>()
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: render(renderer, catalog, &abilities)?,
    }))
}

pub(super) fn render(
    renderer: &RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    abilities: &[&AbilityDefinition],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let bad =
        || RulesTextErrorKind::InvalidProgramShape("station striation axes and charge threshold");
    let first = abilities.first().ok_or_else(bad)?;
    let first_axis = first.static_contributions.first().ok_or_else(bad)?;
    let condition = first_axis.condition.as_ref().ok_or_else(bad)?;
    let crate::PermanentSetQuantifier::SourceCounterCountAtLeast {
        counter: crate::CounterKind::Charge,
        count,
    } = condition.quantifier
    else {
        return Err(bad());
    };
    if condition.negated || condition.predicate != crate::PermanentSetPredicate::default() {
        return Err(bad());
    }
    // This mechanic is emitted only for a later printed clause from the same
    // typed CounterStages node; adjacent independent stages keep their label.
    let continuation = catalog
        .registries
        .mechanics
        .get(first.mechanic)
        .is_some_and(|mechanic| mechanic.external_id == "station.continuation.grant");
    let mut tokens = if continuation {
        Vec::new()
    } else {
        vec![RulesTextToken::Text(format!("{count}+ |"))]
    };
    let mut displayed = 0;
    for ability in abilities {
        if ability.owner != first.owner
            || ability.ordinal != first.ordinal
            || ability.static_contributions.is_empty()
        {
            return Err(bad());
        }
        let direct_static = catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|mechanic| mechanic.external_id == "station.static");
        if direct_static {
            let mut body = (*ability).clone();
            for axis in &mut body.static_contributions {
                if axis.condition != first_axis.condition {
                    return Err(bad());
                }
                axis.condition = None;
            }
            let face = renderer.ability_source(ability.owner).ok_or_else(bad)?;
            let body =
                super::static_render::render_static_operation(renderer, catalog, face, &body)?;
            tokens.push(RulesTextToken::Text(
                if displayed == 0 && continuation {
                    ""
                } else if displayed == 0 {
                    " "
                } else {
                    ", "
                }
                .to_owned(),
            ));
            tokens.extend(body);
            displayed += 1;
            continue;
        }
        for axis in &ability.static_contributions {
            if axis.condition != first_axis.condition
                || axis.selector.object_relation != crate::StaticObjectRelation::Source
            {
                return Err(bad());
            }
            let program = catalog.program(axis.program).ok_or_else(bad)?;
            for operation in crate::decode_static_operations(program).map_err(|_| bad())? {
                let text = match operation {
                    // Printed power/toughness are the striation's separate box,
                    // not another ability line in its Oracle text.
                    StaticOperation::AnimateBasicLand { color: None, .. } => continue,
                    StaticOperation::GrantSelectedKeyword(keyword) => {
                        let word = if displayed == 0 {
                            keyword.oracle_name().to_owned()
                        } else {
                            keyword.oracle_name().to_ascii_lowercase()
                        };
                        vec![RulesTextToken::Text(word)]
                    }
                    StaticOperation::GrantAbility {
                        independent: false,
                        ordinal,
                        only_if_no_rampage: false,
                    } => {
                        let granted = catalog
                            .ability_on_owner(ability.owner, ordinal)
                            .and_then(|id| catalog.ability(id))
                            .ok_or_else(bad)?;
                        renderer.render_ability(granted)?.tokens
                    }
                    _ => return Err(bad()),
                };
                tokens.push(RulesTextToken::Text(
                    if displayed == 0 && continuation {
                        ""
                    } else if displayed == 0 {
                        " "
                    } else {
                        ", "
                    }
                    .to_owned(),
                ));
                tokens.extend(text);
                displayed += 1;
            }
        }
    }
    Ok(tokens)
}
