use crate::{
    CatalogError, EffectCondition, EffectRecipient, EffectSpec, ObjectSetSelector,
    PermanentSetColor, PermanentSetCondition, PermanentSetController, PermanentSetPredicate,
    PermanentSetQuantifier, SemanticRegistries, SourceControllerTurnScope,
};

#[cfg(test)]
#[path = "compiler_permanent_condition_attached_controller.rs"]
pub(crate) mod attached_controller;
#[path = "compiler_permanent_condition_attached_type.rs"]
mod attached_type;

pub(crate) fn wrap_static_effect(
    effect: EffectSpec,
    condition: Option<EffectCondition>,
) -> EffectSpec {
    if let Some(condition) = condition {
        EffectSpec::Conditional {
            condition,
            effect: Box::new(effect),
            otherwise: None,
        }
    } else {
        effect
    }
}

/// A static ability's condition. `program` is the catalog's ID of the
/// ability's own condition program.
pub(crate) fn lower_static(
    registries: &SemanticRegistries,
    condition: &EffectCondition,
    program: Option<crate::ProgramId>,
) -> Result<PermanentSetCondition, CatalogError> {
    if condition.program().is_none() {
        return lower(registries, condition);
    }
    let mut negated = false;
    let mut inner = condition;
    while let EffectCondition::Not(next) = inner {
        negated = !negated;
        inner = next;
    }
    Ok(PermanentSetCondition {
        negated,
        quantifier: PermanentSetQuantifier::Program(program.ok_or(CatalogError::InvalidReference)?),
        predicate: PermanentSetPredicate::default(),
    })
}

pub(crate) fn lower(
    registries: &SemanticRegistries,
    condition: &EffectCondition,
) -> Result<PermanentSetCondition, CatalogError> {
    let mut condition = condition;
    let mut negated = false;
    let mut depth = 0;
    while let EffectCondition::Not(inner) = condition {
        depth += 1;
        if depth >= 8 {
            return Err(CatalogError::InvalidReference);
        }
        negated = !negated;
        condition = inner;
    }
    lower_selected(registries, condition, negated)
}

fn lower_selected(
    registries: &SemanticRegistries,
    condition: &EffectCondition,
    negated: bool,
) -> Result<PermanentSetCondition, CatalogError> {
    if let EffectCondition::OpponentCountersAtLeast(threshold) = condition {
        return Ok(PermanentSetCondition {
            negated,
            quantifier: PermanentSetQuantifier::OpponentCountersAtLeast(*threshold),
            predicate: PermanentSetPredicate::default(),
        });
    }

    if let Some(lowered) = attached_type::lower_condition(registries, condition, negated) {
        return lowered;
    }
    if let EffectCondition::SourceControllerControlsSnowLand = condition {
        let land = registries
            .card_types
            .id_for("Land")
            .ok_or(CatalogError::MissingSemantic)?;
        let snow = registries
            .supertypes
            .id_for("Snow")
            .ok_or(CatalogError::MissingSemantic)?;
        return Ok(PermanentSetCondition {
            negated,
            quantifier: PermanentSetQuantifier::AnyPermanent,
            predicate: PermanentSetPredicate {
                card_types: vec![land],
                required_supertypes: vec![snow],
                controller: Some(PermanentSetController::SourceController),
                ..PermanentSetPredicate::default()
            },
        });
    }
    if let EffectCondition::SourceControllerGraveyardFilteredCountAtLeast { filter, minimum } =
        condition
    {
        let mut predicate = PermanentSetPredicate::default();
        match filter {
            crate::GraveyardCardFilter::Types(types) if !types.is_empty() => {
                predicate.card_types = types
                    .iter()
                    .map(|ty| {
                        registries
                            .card_types
                            .id_for(ty.oracle_name())
                            .ok_or(CatalogError::MissingSemantic)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                predicate.card_types.sort_unstable();
                predicate.card_types.dedup();
            }
            crate::GraveyardCardFilter::Subtype(name) => {
                predicate.required_subtypes =
                    lower_subtypes(registries, std::slice::from_ref(name))?;
            }
            crate::GraveyardCardFilter::Types(_) => return Err(CatalogError::InvalidReference),
        }
        if *minimum == 0 {
            return Err(CatalogError::InvalidReference);
        }
        return Ok(PermanentSetCondition {
            negated,
            quantifier: PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(*minimum),
            predicate,
        });
    }
    if let Some(lowered) = crate::compiler_metalcraft::lower_count(registries, condition, negated) {
        return lowered;
    }
    if let Some(lowered) = lower_player_condition(condition, negated) {
        return Ok(lowered);
    }
    // A bare turn scope selects no permanents, so it folds its negation into
    // the scope instead of negating an empty set.
    if let EffectCondition::SourceControllerIsActivePlayer = condition {
        return Ok(PermanentSetCondition {
            negated: false,
            quantifier: PermanentSetQuantifier::AnyPermanent,
            predicate: PermanentSetPredicate {
                source_controller_turn: Some(if negated {
                    SourceControllerTurnScope::NonActivePlayer
                } else {
                    SourceControllerTurnScope::ActivePlayer
                }),
                ..PermanentSetPredicate::default()
            },
        });
    }
    match condition {
        EffectCondition::SourceCounterCountExact { counter, count } => {
            return Ok(PermanentSetCondition {
                negated,
                quantifier: PermanentSetQuantifier::SourceCounterCountExact {
                    counter: *counter,
                    count: *count,
                },
                predicate: PermanentSetPredicate::default(),
            });
        }
        EffectCondition::SourceCounterCountAtLeast { counter, count } => {
            return Ok(PermanentSetCondition {
                negated,
                quantifier: PermanentSetQuantifier::SourceCounterCountAtLeast {
                    counter: *counter,
                    count: *count,
                },
                predicate: PermanentSetPredicate::default(),
            });
        }
        _ => {}
    }
    if matches!(
        condition,
        EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor
    ) {
        return Ok(PermanentSetCondition {
            negated,
            quantifier: PermanentSetQuantifier::UniqueMostCommonColor,
            predicate: PermanentSetPredicate {
                controller: Some(PermanentSetController::SourceChosenPlayer { slot: 0 }),
                color: Some(PermanentSetColor::SourceChosenColor { slot: 0 }),
                nontoken: true,
                ..PermanentSetPredicate::default()
            },
        });
    }
    let (
        controller,
        color,
        card_types,
        required_subtypes,
        excluded_subtypes,
        nontoken,
        original_expansion,
        exclude_source,
    ) = match condition {
        EffectCondition::ObjectSetNonEmpty(selector) => {
            if selector.region != vizier_rules::RegionKind::Battlefield
                || selector.region_owner.is_some()
                || selector.owner.is_some()
                || selector.color_negated
            {
                return Err(CatalogError::InvalidReference);
            }
            let controller = lower_controller(selector.controller)?;
            if matches!(selector.color, Some(PermanentSetColor::SourceChosenColor { slot }) if slot >= 16)
                || selector.color == Some(PermanentSetColor::Constant(crate::ManaColor::Colorless))
                || matches!(selector.color, Some(PermanentSetColor::AnyOfTwo(first, second)) if first == second || first == crate::ManaColor::Colorless || second == crate::ManaColor::Colorless)
            {
                return Err(CatalogError::InvalidReference);
            }
            let mut card_types = selector
                .permanent_types
                .iter()
                .map(|ty| {
                    registries
                        .card_types
                        .id_for(ty.oracle_name())
                        .ok_or(CatalogError::MissingSemantic)
                })
                .collect::<Result<Vec<_>, _>>()?;
            card_types.sort_unstable();
            card_types.dedup();
            (
                controller,
                selector.color,
                card_types,
                selector.required_subtypes.clone(),
                selector.excluded_subtypes.clone(),
                selector.nontoken,
                selector.original_expansion,
                selector.exclude_source,
            )
        }
        EffectCondition::OpponentControlsPermanent { color } => (
            Some(PermanentSetController::OpponentOfSourceController),
            Some(PermanentSetColor::Constant(*color)),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
            None,
            false,
        ),
        _ => return Err(CatalogError::InvalidReference),
    };
    Ok(PermanentSetCondition {
        negated,
        quantifier: PermanentSetQuantifier::AnyPermanent,
        predicate: PermanentSetPredicate {
            card_types,
            required_supertypes: Vec::new(),
            required_subtypes: lower_subtypes(registries, &required_subtypes)?,
            excluded_subtypes: lower_subtypes(registries, &excluded_subtypes)?,
            controller,
            color,
            nontoken,
            original_expansion,
            exclude_source,
            attached_basic_land_type: None,
            source_controller_turn: None,
        },
    })
}

pub(crate) fn battlefield_selector(
    controller: Option<EffectRecipient>,
    color: Option<PermanentSetColor>,
    nontoken: bool,
) -> ObjectSetSelector {
    ObjectSetSelector {
        region: vizier_rules::RegionKind::Battlefield,
        color_negated: false,
        region_owner: None,
        owner: None,
        controller,
        color,
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

fn lower_player_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<PermanentSetCondition> {
    if matches!(condition, EffectCondition::SourceEquipped) {
        return Some(PermanentSetCondition {
            quantifier: crate::PermanentSetQuantifier::SourceEquipped,
            predicate: crate::PermanentSetPredicate::default(),
            negated,
        });
    }
    crate::compiler_storied::lower_condition(condition, negated)
        .or_else(|| crate::compiler_ascend::lower_condition(condition, negated))
        .or_else(|| crate::compiler_lieutenant::lower_condition(condition, negated))
        .or_else(|| crate::compiler_max_speed::lower_condition(condition, negated))
        .or_else(|| crate::compiler_fateful_hour::lower_condition(condition, negated))
        .or_else(|| crate::compiler_hellbent::lower_condition(condition, negated))
        .or_else(|| crate::compiler_infusion::lower_condition(condition, negated))
        .or_else(|| crate::compiler_celebration::lower_condition(condition, negated))
        .or_else(|| crate::compiler_threshold::lower_condition(condition, negated))
        .or_else(|| crate::compiler_delirium::lower(condition, negated))
        .or_else(|| crate::compiler_descend::lower_condition(condition, negated))
}

fn lower_subtypes(
    registries: &SemanticRegistries,
    names: &[String],
) -> Result<Vec<crate::SubtypeId>, CatalogError> {
    let mut ids = names
        .iter()
        .map(|name| {
            registries
                .subtypes
                .id_for(name)
                .ok_or(CatalogError::MissingSemantic)
        })
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort_unstable();
    ids.dedup();
    Ok::<_, CatalogError>(ids)
}

fn lower_controller(
    controller: Option<EffectRecipient>,
) -> Result<Option<PermanentSetController>, CatalogError> {
    Ok(match controller {
        None => None,
        Some(EffectRecipient::AbilityController) => Some(PermanentSetController::SourceController),
        Some(EffectRecipient::ChosenPlayer { slot }) if slot < 16 => {
            Some(PermanentSetController::SourceChosenPlayer { slot })
        }
        Some(EffectRecipient::TargetController) => {
            Some(PermanentSetController::OpponentOfSourceController)
        }
        Some(EffectRecipient::AttachedObject) => {
            Some(PermanentSetController::AttachedObjectController)
        }
        _ => return Err(CatalogError::InvalidReference),
    })
}
