use super::fragments::{TokenBuilder, append_power_toughness_modifier, attached_subject};
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, NumberExpr,
    OpponentCounterThreshold, PermanentSetPredicate, PermanentSetQuantifier, StaticObjectRelation,
    StaticOperation,
};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("opponent counter threshold")
}

pub(super) fn condition(
    threshold: OpponentCounterThreshold,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if threshold.counter != CounterKind::Poison || threshold.count == 0 {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("an opponent has ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(threshold.count)),
        style: NumberStyle::Word,
    }));
    output.text(" or more ");
    output.text("poison counters");
    Ok(output.finish())
}

pub(super) fn static_bonus(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = &ability
        .static_contributions
        .first()
        .ok_or_else(invalid)?
        .selector;
    let attached = selector.object_relation == StaticObjectRelation::AttachedToSource;
    if selector.object_relation != StaticObjectRelation::Source && !attached {
        return Err(invalid());
    }
    if attached {
        let target = super::fragments::attached_aura_target(catalog, face)?;
        if target.predicate
            != crate::TargetPredicate::PermanentTypes(selector.permanent_types.clone())
            || !selector.excluded_permanent_types.is_empty()
            || !selector.subtypes.is_empty()
            || selector.supertype.is_some()
            || selector.color.is_some()
            || selector.color_negated
            || selector.controller != crate::StaticControllerScope::Any
            || selector.tapped.is_some()
            || selector.source_tapped.is_some()
            || selector.object_filter.is_some()
            || selector.predicate.is_some()
            || selector.attacking
            || selector.blocking
        {
            return Err(invalid());
        }
    }
    let mut threshold = None;
    let mut modifier = None;
    let mut keywords = Vec::new();
    for contribution in &ability.static_contributions {
        if &contribution.selector != selector {
            return Err(invalid());
        }
        let guard = contribution.condition.as_ref().ok_or_else(invalid)?;
        let PermanentSetQuantifier::OpponentCountersAtLeast(current) = guard.quantifier else {
            return Err(invalid());
        };
        if guard.negated
            || guard.predicate != PermanentSetPredicate::default()
            || threshold.is_some_and(|old| old != current)
        {
            return Err(invalid());
        }
        threshold = Some(current);
        let program = catalog.program(contribution.program).ok_or_else(invalid)?;
        let StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword,
        } = crate::decode_static_operation(program).map_err(|_| invalid())?
        else {
            return Err(invalid());
        };
        if (power, toughness) != (0, 0)
            && (!attached || modifier.replace((power, toughness)).is_some())
        {
            return Err(invalid());
        }
        keywords.extend(keyword);
    }
    if keywords.is_empty() && modifier.is_none() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Corrupted — As long as ");
    output.extend(condition(threshold.ok_or_else(invalid)?)?);
    output.text(", ");
    if attached {
        output.extend(attached_subject(catalog, face, false)?);
    } else {
        output.text("this creature");
    }
    if let Some((power, toughness)) = modifier {
        let additional = face.abilities.iter().filter_map(|id| catalog.ability(*id)).any(|other| {
            other.static_contributions.iter().any(|contribution| {
                contribution.condition.is_none()
                    && &contribution.selector == selector
                    && catalog.program(contribution.program).is_some_and(|program| {
                        matches!(crate::decode_static_operation(program), Ok(StaticOperation::ModifyPowerToughness { power, toughness, .. }) if (power, toughness) != (0, 0))
                    })
            })
        });
        output.text(if additional {
            " gets an additional "
        } else {
            " gets "
        });
        append_power_toughness_modifier(
            &mut output,
            NumberExpr::Constant(power),
            NumberExpr::Constant(toughness),
        );
        if !keywords.is_empty() {
            output.text(" and");
        }
    }
    if !keywords.is_empty() {
        output.text(" has ");
    }
    for (index, keyword) in keywords.iter().enumerate() {
        if index > 0 {
            output.text(" and ");
        }
        let id = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or_else(invalid)?;
        output.token(RulesTextToken::Keyword(id, TermCase::Lowercase));
    }
    output.text(".");
    Ok(output.finish())
}

pub(super) fn cost(
    generic: u32,
    threshold: OpponentCounterThreshold,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    output.text("Corrupted — This spell costs ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" less to cast if ");
    output.extend(condition(threshold)?);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn sacrifice(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut ordinary = ability.clone();
    let threshold = ordinary
        .resolution_sacrifice
        .as_mut()
        .and_then(|s| s.unless_opponent_counters.take())
        .ok_or_else(invalid)?;
    let mut tokens = super::trigger_contract_render::sacrifice::render_enters_sacrifice_creature(
        catalog, &ordinary,
    )?;
    let Some(RulesTextToken::Text(text)) = tokens.last_mut() else {
        return Err(invalid());
    };
    *text = text.strip_suffix('.').ok_or_else(invalid)?.to_owned();
    tokens.insert(0, RulesTextToken::Text("Corrupted — ".to_owned()));
    tokens.push(RulesTextToken::Text(" unless ".to_owned()));
    tokens.extend(condition(threshold)?);
    tokens.push(RulesTextToken::Text(".".to_owned()));
    Ok(tokens)
}
