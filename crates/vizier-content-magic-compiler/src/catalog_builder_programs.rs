#[allow(
    clippy::wildcard_imports,
    reason = "the program-binding shard shares the catalog builder's private type vocabulary"
)]
use super::*;

pub(super) fn resolution_object_definitions(
    objects: &[crate::ResolutionObjectSpec],
) -> Vec<ResolutionObjectDefinition> {
    objects
        .iter()
        .map(|object| match object {
            crate::ResolutionObjectSpec::Source => ResolutionObjectDefinition::Source,
            crate::ResolutionObjectSpec::TargetGroup(group) => {
                ResolutionObjectDefinition::TargetGroup(*group)
            }
        })
        .collect()
}

pub(super) fn push_mode_programs(
    catalog: &mut CatalogAssembler,
    ability: &CompiledAbility,
    primary: ProgramId,
) -> Result<Vec<ProgramId>, CatalogError> {
    ability
        .modes
        .iter()
        .enumerate()
        .map(|(index, mode)| {
            if index == 0 && mode.program == ability.program {
                Ok(primary)
            } else {
                let id = dense_id(catalog.program_count())?;
                catalog.push_program(mode.program.clone());
                Ok(id)
            }
        })
        .collect()
}

pub(super) fn push_optional_program(
    catalog: &mut CatalogAssembler,
    program: Option<&Program>,
) -> Result<Option<ProgramId>, CatalogError> {
    program
        .map(|program| {
            let id = dense_id(catalog.program_count())?;
            catalog.push_program(program.clone());
            Ok(id)
        })
        .transpose()
}

pub(super) fn push_resolution_payment_cost(
    catalog: &mut CatalogAssembler,
    payment: Option<&crate::ResolutionPaymentSpec>,
) -> Result<Option<ResolutionPaymentCost>, CatalogError> {
    let Some(payment) = payment else {
        return Ok(None);
    };
    let cost = match &payment.cost {
        crate::ResolutionPaymentCostSpec::FixedReflexive { cost, reflexive } => {
            let id: CostExprId = dense_id(catalog.cost_count())?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::FixedReflexive {
                cost: id,
                reflexive_ordinal: reflexive.ordinal,
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::Fixed(cost) => {
            let id: CostExprId = dense_id(catalog.cost_count())?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::Fixed(id)
        }
        crate::ability_spec::ResolutionPaymentCostSpec::CollectEvidence {
            minimum_mana_value,
            reflexive,
        } => ResolutionPaymentCost::CollectEvidence {
            minimum_mana_value: *minimum_mana_value,
            reflexive_ordinal: reflexive.as_ref().map(|value| value.ordinal),
        },
        crate::ability_spec::ResolutionPaymentCostSpec::PlayerCounters {
            counter,
            minimum,
            reflexive,
        } => ResolutionPaymentCost::PlayerCounters {
            counter: *counter,
            minimum: *minimum,
            reflexive_ordinal: reflexive.ordinal,
        },
        crate::ability_spec::ResolutionPaymentCostSpec::AnyAmount => {
            ResolutionPaymentCost::AnyAmount
        }
        crate::ability_spec::ResolutionPaymentCostSpec::AnteTopCardOfLibrary => {
            ResolutionPaymentCost::AnteTopCardOfLibrary
        }
        crate::ability_spec::ResolutionPaymentCostSpec::SourceCounters { counter, amount } => {
            ResolutionPaymentCost::SourceCounters {
                counter: *counter,
                amount: amount.clone(),
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::DynamicGeneric(expression) => {
            ResolutionPaymentCost::DynamicGeneric(resolution_number_expression(expression))
        }
        crate::ability_spec::ResolutionPaymentCostSpec::MoveSelectedPermanents {
            destination,
            selection,
            quantity_variable,
            minimum,
            maximum,
            exact_source_counter,
            mandatory,
        } => ResolutionPaymentCost::MoveSelectedPermanents {
            mandatory: *mandatory,
            destination: *destination,
            selection: crate::ResolutionPermanentSelectionDefinition {
                card_types: card_type_ids(catalog.registries(), &selection.permanent_types)?,
                required_subtypes: selection
                    .required_subtypes
                    .iter()
                    .map(|subtype| registry_id(&catalog.registries().subtypes, subtype))
                    .collect::<Result<Vec<_>, _>>()?,
                color: selection.color,
                tapped: selection.tapped,
                excluded_keywords: selection
                    .excluded_keywords
                    .iter()
                    .map(|keyword| {
                        registry_id(&catalog.registries().keywords, keyword.oracle_name())
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                controller: selection.controller,
                creator: selection.creator,
            },
            quantity_variable: *quantity_variable,
            minimum: *minimum,
            maximum: *maximum,
            exact_source_counter: *exact_source_counter,
        },
        crate::ability_spec::ResolutionPaymentCostSpec::PerSelectedPermanent {
            cost,
            selection,
        } => {
            let card_types = card_type_ids(catalog.registries(), &selection.permanent_types)?;
            let id: CostExprId = dense_id(catalog.cost_count())?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::PerSelectedPermanent {
                cost: id,
                selection: crate::ResolutionPermanentSelectionDefinition {
                    card_types,
                    required_subtypes: selection
                        .required_subtypes
                        .iter()
                        .map(|subtype| registry_id(&catalog.registries().subtypes, subtype))
                        .collect::<Result<Vec<_>, _>>()?,
                    color: selection.color,
                    tapped: selection.tapped,
                    excluded_keywords: selection
                        .excluded_keywords
                        .iter()
                        .map(|keyword| {
                            registry_id(&catalog.registries().keywords, keyword.oracle_name())
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    controller: selection.controller,
                    creator: selection.creator,
                },
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounter { cost, counter } => {
            let id: CostExprId = dense_id(catalog.cost_count())?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::PerSourceCounter {
                cost: id,
                counter: *counter,
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterLife {
            amount,
            counter,
        } => ResolutionPaymentCost::PerSourceCounterLife {
            amount: *amount,
            counter: *counter,
        },
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterPlacement {
            counter,
            placed_counter,
            amount,
        } => ResolutionPaymentCost::PerSourceCounterPlacement {
            counter: *counter,
            placed_counter: *placed_counter,
            amount: *amount,
        },
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounterAndLife {
            cost,
            counter,
            life,
        } => {
            let id: CostExprId = dense_id(catalog.cost_count())?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::PerSourceCounterAndLife {
                cost: id,
                counter: *counter,
                life: *life,
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::DiscardCards { count } => {
            ResolutionPaymentCost::DiscardCards { count: *count }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::MillCards { count } => {
            ResolutionPaymentCost::MillCards { count: *count }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::Life { amount } => {
            ResolutionPaymentCost::Life { amount: *amount }
        }
    };
    Ok(Some(cost))
}

pub(super) fn resolution_number_expression(
    expression: &crate::ResolutionNumberExpressionSpec,
) -> ResolutionNumberExpression {
    expression.clone()
}

pub(super) fn resolution_object_choice(
    registries: &SemanticRegistries,
    choice: &crate::ResolutionObjectChoiceSpec,
) -> Result<ResolutionObjectChoiceDefinition, CatalogError> {
    Ok(ResolutionObjectChoiceDefinition {
        predicate: target_predicate(registries, &choice.predicate)?,
        source_player: choice.source_player,
        chooser: choice.chooser,
        minimum: choice.minimum,
        maximum: choice.maximum,
        reveal: choice.reveal,
    })
}

pub(super) fn push_mode_choice(
    catalog: &mut CatalogAssembler,
    token_ids: &BTreeMap<TokenKey, TokenDefId>,
    ability: &CompiledAbility,
    mode_programs: &[ProgramId],
    mode_continuous: &[Vec<ProgramId>],
) -> Result<Option<ModeChoiceDefinition>, CatalogError> {
    ability
        .spec
        .mode_choice
        .as_ref()
        .map(|choice| {
            let modes = ability
                .modes
                .iter()
                .zip(mode_programs.iter().copied())
                .map(|(mode, program)| {
                    let index = usize::try_from(mode.ordinal - 1).expect("mode ordinal");
                    let effects = &choice.modes[index].effects;
                    Ok(ModeDefinition {
                        continuous_programs: mode_continuous[index].clone(),
                        resolution_object_choice:
                            crate::compiler_ordered_zones::inspected_hand_choice(effects)
                                .map(|choice| {
                                    resolution_object_choice(catalog.registries(), choice)
                                        .map(Box::new)
                                })
                                .transpose()?,
                        token_definitions: effects
                            .iter()
                            .flat_map(EffectSpec::tokens)
                            .map(|token| {
                                token_ids
                                    .get(&TokenKey::new(token))
                                    .copied()
                                    .ok_or(CatalogError::InvalidReference)
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                        ordinal: mode.ordinal,
                        targets: target_groups(catalog.registries(), &mode.targets)?,
                        program,
                    })
                })
                .collect::<Result<Vec<_>, CatalogError>>()?;
            Ok(ModeChoiceDefinition {
                commander_both: choice.extension.commander_both,
                allow_repetition: choice.allow_repetition,
                spree_costs: choice
                    .extension
                    .spree_costs
                    .iter()
                    .map(|cost| {
                        let id = dense_id(catalog.cost_count())?;
                        catalog.push_cost(cost.clone());
                        Ok::<CostExprId, CatalogError>(id)
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                awaken: choice
                    .extension
                    .awaken
                    .as_ref()
                    .map(|awaken| {
                        let id = dense_id(catalog.cost_count())?;
                        catalog.push_cost(awaken.mana_cost.clone());
                        Ok::<_, CatalogError>(vizier_content_magic::AwakenDefinition {
                            mana_cost: id,
                            amount: awaken.amount,
                        })
                    })
                    .transpose()?,
                cleave: choice
                    .extension
                    .cleave
                    .as_ref()
                    .map(|cost| {
                        let id = dense_id(catalog.cost_count())?;
                        catalog.push_cost(cost.mana_cost.clone());
                        Ok::<vizier_content_magic::CleaveDefinition, CatalogError>(
                            vizier_content_magic::CleaveDefinition {
                                mana_cost: id,
                                mechanic: registry_id(
                                    &catalog.registries().mechanics,
                                    &cost.mechanic,
                                )?,
                            },
                        )
                    })
                    .transpose()?,
                overload: choice
                    .extension
                    .overload
                    .as_ref()
                    .map(|cost| {
                        let id = dense_id(catalog.cost_count())?;
                        catalog.push_cost(cost.clone());
                        Ok::<CostExprId, CatalogError>(id)
                    })
                    .transpose()?,
                escalate: entwine::add(catalog, choice.extension.escalate.as_ref())?,
                entwine: entwine::add(catalog, choice.extension.entwine.as_ref())?,
                minimum: choice.minimum,
                maximum: choice.maximum,
                modes,
            })
        })
        .transpose()
}
