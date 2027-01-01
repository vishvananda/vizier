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
                let id = catalog.next_program_id()?;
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
            let id = catalog.next_program_id()?;
            catalog.push_program(program.clone());
            Ok(id)
        })
        .transpose()
}

/// Push the program that states the X of an activation and name it there.
pub(super) fn push_stated_x(
    catalog: &mut CatalogAssembler,
    ability: &CompiledAbility,
    activation: &mut Option<vizier_content_magic::ActivationDefinition>,
) -> Result<(), CatalogError> {
    let Some(value) = stated_x(ability) else {
        return Ok(());
    };
    let activation = activation.as_mut().ok_or(CatalogError::InvalidReference)?;
    let program = catalog.next_program_id()?;
    catalog.push_program(value.value.program.clone());
    activation.variable_mana_cost_value = Some(vizier_content_magic::StatedX {
        value: vizier_content_magic::StaticContributionValue {
            program,
            register: value.value.register,
        },
        of_exiled_card: value.of_exiled_card,
    });
    Ok(())
}

/// The program that states the X of an activation.
pub(super) fn stated_x(
    ability: &CompiledAbility,
) -> Option<&vizier_content_magic::StatedX<Program>> {
    ability
        .spec
        .activation
        .as_ref()
        .and_then(|activation| activation.variable_mana_cost_value.as_ref())
}

/// Push the program that counts an ability's own cost change and name it on
/// the activation. Only an activated ability can carry one.
pub(super) fn push_cost_adjustment(
    catalog: &mut CatalogAssembler,
    ability: &CompiledAbility,
    activation: &mut Option<vizier_content_magic::ActivationDefinition>,
) -> Result<(), CatalogError> {
    let Some(adjustment) = &ability.activation_cost_adjustment else {
        return Ok(());
    };
    let activation = activation.as_mut().ok_or(CatalogError::InvalidReference)?;
    let program = catalog.next_program_id()?;
    catalog.push_program(adjustment.program.clone());
    activation.cost_adjustment = Some(vizier_content_magic::ActivationCostAdjustment {
        program,
        count: adjustment.count,
        per: adjustment.per,
        colored: adjustment.colored,
        direction: adjustment.direction,
    });
    Ok(())
}

pub(super) fn static_selector_bound_count(ability: &CompiledAbility) -> usize {
    let counted = |selector: &crate::StaticPermanentSelector| {
        selector.predicate.as_deref().map_or(0, |spec| {
            spec.inputs
                .iter()
                .filter(|input| matches!(input, crate::TargetSpecPredicateInput::Counted(_)))
                .count()
        })
    };
    if let Some(selector) = &ability.static_selector {
        counted(selector)
    } else {
        super::static_builder::contribution_selectors(&ability.spec)
            .into_iter()
            .map(|(selector, _)| counted(&selector))
            .sum()
    }
}

/// Push the program that counts a static ability's change of power and
/// toughness, and name it on the one contribution of the ability.
pub(super) fn push_static_value(
    catalog: &mut CatalogAssembler,
    ability: &CompiledAbility,
    contributions: &mut [vizier_content_magic::StaticContribution],
) -> Result<(), CatalogError> {
    if let Some(selector) = &ability.static_selector {
        if let Some(spec) = selector.predicate.as_deref()
            && spec
                .inputs
                .iter()
                .any(|input| matches!(input, crate::TargetSpecPredicateInput::Counted(_)))
        {
            let [contribution] = contributions else {
                return Err(CatalogError::InvalidReference);
            };
            contribution.selector.predicate =
                Some(Box::new(selection_predicate_with_programs(catalog, spec)?));
        }
    } else {
        for ((selector, _), contribution) in
            super::static_builder::contribution_selectors(&ability.spec)
                .into_iter()
                .zip(contributions.iter_mut())
        {
            if let Some(spec) = selector.predicate.as_deref()
                && spec
                    .inputs
                    .iter()
                    .any(|input| matches!(input, crate::TargetSpecPredicateInput::Counted(_)))
            {
                contribution.selector.predicate =
                    Some(Box::new(selection_predicate_with_programs(catalog, spec)?));
            }
        }
    }
    let Some(value) = &ability.static_value else {
        return Ok(());
    };
    let [contribution] = contributions else {
        return Err(CatalogError::InvalidReference);
    };
    let program = catalog.next_program_id()?;
    catalog.push_program(value.program.clone());
    contribution.value = Some(vizier_content_magic::StaticContributionValue {
        program,
        register: value.register,
    });
    Ok(())
}

pub(super) fn selection_predicate_with_programs(
    catalog: &mut CatalogAssembler,
    object: &crate::ability_spec::SelectionPredicateSpec,
) -> Result<vizier_content_magic::SelectionPredicateDefinition, CatalogError> {
    let inputs = object
        .inputs
        .iter()
        .map(|input| {
            Ok(match input {
                crate::TargetSpecPredicateInput::Source => {
                    vizier_content_magic::TargetPredicateInput::Source
                }
                crate::TargetSpecPredicateInput::Controller => {
                    vizier_content_magic::TargetPredicateInput::Controller
                }
                crate::TargetSpecPredicateInput::Subtype(subtype) => {
                    vizier_content_magic::TargetPredicateInput::Subtype(registry_id(
                        &catalog.registries().subtypes,
                        subtype,
                    )?)
                }
                crate::TargetSpecPredicateInput::Counted(value) => {
                    let program = catalog.next_program_id()?;
                    catalog.push_program(value.program.clone());
                    vizier_content_magic::TargetPredicateInput::Counted {
                        program,
                        register: value.register,
                    }
                }
                crate::TargetSpecPredicateInput::ChosenX
                | crate::TargetSpecPredicateInput::EventPlayer
                | crate::TargetSpecPredicateInput::SourceSuccessor
                | crate::TargetSpecPredicateInput::EventSuccessor
                | crate::TargetSpecPredicateInput::DefendingPlayer
                | crate::TargetSpecPredicateInput::ActivePlayer
                | crate::TargetSpecPredicateInput::EventObject(_)
                | crate::TargetSpecPredicateInput::ControllerGraveyardSize
                | crate::TargetSpecPredicateInput::SourceTimesKicked
                | crate::TargetSpecPredicateInput::ScaledX { .. }
                | crate::TargetSpecPredicateInput::EventAmount => {
                    return Err(CatalogError::InvalidReference);
                }
            })
        })
        .collect::<Result<_, CatalogError>>()?;
    Ok(vizier_content_magic::SelectionPredicateDefinition {
        predicate: object.predicate.clone(),
        inputs,
    })
}

pub(super) fn selection_predicate(
    registries: &SemanticRegistries,
    object: Option<&crate::ability_spec::SelectionPredicateSpec>,
) -> Result<Option<vizier_content_magic::SelectionPredicateDefinition>, CatalogError> {
    object
        .map(|object| {
            let inputs = object
                .inputs
                .iter()
                .map(|input| {
                    Ok(match input {
                        crate::TargetSpecPredicateInput::Source => {
                            vizier_content_magic::TargetPredicateInput::Source
                        }
                        crate::TargetSpecPredicateInput::Controller => {
                            vizier_content_magic::TargetPredicateInput::Controller
                        }
                        crate::TargetSpecPredicateInput::Subtype(subtype) => {
                            vizier_content_magic::TargetPredicateInput::Subtype(registry_id(
                                &registries.subtypes,
                                subtype,
                            )?)
                        }
                        // A cost names the X that its payer announced.
                        crate::TargetSpecPredicateInput::ChosenX => {
                            vizier_content_magic::TargetPredicateInput::ChosenX
                        }
                        // A selection is made while its ability resolves.
                        crate::TargetSpecPredicateInput::Counted(_)
                        | crate::TargetSpecPredicateInput::EventPlayer
                        | crate::TargetSpecPredicateInput::SourceSuccessor
                        | crate::TargetSpecPredicateInput::EventSuccessor
                        | crate::TargetSpecPredicateInput::DefendingPlayer
                        | crate::TargetSpecPredicateInput::ActivePlayer
                        | crate::TargetSpecPredicateInput::EventObject(_)
                        | crate::TargetSpecPredicateInput::ControllerGraveyardSize
                        | crate::TargetSpecPredicateInput::SourceTimesKicked
                        | crate::TargetSpecPredicateInput::ScaledX { .. }
                        | crate::TargetSpecPredicateInput::EventAmount => {
                            return Err(CatalogError::InvalidReference);
                        }
                    })
                })
                .collect::<Result<_, CatalogError>>()?;
            Ok(vizier_content_magic::SelectionPredicateDefinition {
                predicate: object.predicate.clone(),
                inputs,
            })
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
            let id: CostExprId = catalog.next_cost_id()?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::FixedReflexive {
                cost: id,
                reflexive_ordinal: reflexive.ordinal,
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::CostList { mana, parts } => {
            let mana = mana
                .as_ref()
                .map(|cost| {
                    let id: CostExprId = catalog.next_cost_id()?;
                    catalog.push_cost(cost.clone());
                    Ok::<_, CatalogError>(id)
                })
                .transpose()?;
            ResolutionPaymentCost::CostList {
                mana,
                parts: super::additional_cost::lower_costs(parts, catalog.registries())?,
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::Fixed(cost) => {
            let id: CostExprId = catalog.next_cost_id()?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::Fixed(id)
        }
        crate::ability_spec::ResolutionPaymentCostSpec::CollectEvidence {
            exile_event_card,
            minimum_mana_value,
            reflexive,
        } => ResolutionPaymentCost::CollectEvidence {
            exile_event_card: *exile_event_card,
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
        crate::ability_spec::ResolutionPaymentCostSpec::AnyLife { optional } => {
            ResolutionPaymentCost::AnyLife {
                optional: *optional,
            }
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
                object: selection_predicate(catalog.registries(), selection.object.as_ref())?,
            },
            quantity_variable: *quantity_variable,
            minimum: *minimum,
            maximum: *maximum,
            exact_source_counter: *exact_source_counter,
        },
        crate::ability_spec::ResolutionPaymentCostSpec::MoveSelectedCards {
            zone,
            owner,
            object,
            count,
            destination,
        } => ResolutionPaymentCost::MoveSelectedCards {
            zone: *zone,
            owner: *owner,
            object: selection_predicate(catalog.registries(), object.as_ref())?,
            count: *count,
            destination: *destination,
        },
        crate::ability_spec::ResolutionPaymentCostSpec::PerSelectedPermanent {
            cost,
            selection,
        } => {
            let card_types = card_type_ids(catalog.registries(), &selection.permanent_types)?;
            let id: CostExprId = catalog.next_cost_id()?;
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
                    object: selection_predicate(catalog.registries(), selection.object.as_ref())?,
                },
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::PerSourceCounter { cost, counter } => {
            let id: CostExprId = catalog.next_cost_id()?;
            catalog.push_cost(cost.clone());
            ResolutionPaymentCost::PerSourceCounter {
                cost: id,
                counter: *counter,
            }
        }
        crate::ability_spec::ResolutionPaymentCostSpec::SourcePowerLife => {
            ResolutionPaymentCost::SourcePowerLife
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
            let id: CostExprId = catalog.next_cost_id()?;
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
        crate::ability_spec::ResolutionPaymentCostSpec::FixedPlayerCounters { counter, amount } => {
            ResolutionPaymentCost::FixedPlayerCounters {
                counter: *counter,
                amount: *amount,
            }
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
            let shape = crate::modal_x_targets::ability_shape(ability);
            if shape == crate::modal_x_targets::Shape::Unsupported {
                return Err(CatalogError::InvalidReference);
            }
            let mixed_x = shape == crate::modal_x_targets::Shape::Mixed;
            let choices = &choice.extension.object_choices;
            let definitions = &choice.extension.tokens;
            if (!choices.is_empty() && choices.len() != ability.modes.len())
                || (!definitions.is_empty() && definitions.len() != ability.modes.len())
            {
                return Err(CatalogError::InvalidReference);
            }
            let modes = ability
                .modes
                .iter()
                .zip(mode_programs.iter().copied())
                .map(|(mode, program)| {
                    let index = usize::try_from(mode.ordinal - 1).expect("mode ordinal");
                    let effects = &choice.modes[index].effects;
                    let values = super::target_values::push(catalog, &mode.targets)?;
                    Ok(ModeDefinition {
                        continuous_programs: mode_continuous[index].clone(),
                        resolution_object_choice: choices
                            .get(index)
                            .and_then(Option::as_deref)
                            .or_else(|| {
                                crate::compiler_ordered_zones::inspected_hand_choice(effects)
                            })
                            .map(|choice| {
                                resolution_object_choice(catalog.registries(), choice).map(Box::new)
                            })
                            .transpose()?,
                        token_definitions: effects
                            .iter()
                            .flat_map(EffectSpec::tokens)
                            .chain(definitions.get(index).into_iter().flatten())
                            .map(|token| {
                                token_ids
                                    .get(&TokenKey::new(token))
                                    .copied()
                                    .ok_or(CatalogError::InvalidReference)
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                        ordinal: mode.ordinal,
                        targets: if mixed_x {
                            super::targets::modal_x_target_groups(
                                catalog.registries(),
                                &mode.targets,
                                &values,
                            )?
                        } else {
                            target_groups(catalog.registries(), &mode.targets, &values)?
                        },
                        program,
                    })
                })
                .collect::<Result<Vec<_>, CatalogError>>()?;
            Ok(ModeChoiceDefinition {
                chooser: choice.extension.chooser,
                branch: match &choice.extension.branch {
                    None => None,
                    Some(crate::CastingBranchSpec::Kicker) => {
                        Some(vizier_content_magic::CastingBranch::Kicker)
                    }
                    Some(crate::CastingBranchSpec::Gift) => {
                        Some(vizier_content_magic::CastingBranch::Gift)
                    }
                    Some(crate::CastingBranchSpec::Madness) => {
                        Some(vizier_content_magic::CastingBranch::Madness)
                    }
                    Some(crate::CastingBranchSpec::Teamwork) => {
                        Some(vizier_content_magic::CastingBranch::Teamwork)
                    }
                    Some(crate::CastingBranchSpec::TeamworkBoth) => {
                        Some(vizier_content_magic::CastingBranch::TeamworkBoth)
                    }
                    Some(crate::CastingBranchSpec::KickerModes) => {
                        Some(vizier_content_magic::CastingBranch::KickerModes)
                    }
                    Some(crate::CastingBranchSpec::Bargain) => {
                        Some(vizier_content_magic::CastingBranch::Bargain)
                    }
                    Some(crate::CastingBranchSpec::AdditionalCost(cost)) => {
                        entwine::add(catalog, Some(cost))?
                            .map(vizier_content_magic::CastingBranch::AdditionalCost)
                    }
                },
                unchosen: choice.extension.unchosen,
                commander_both: choice.extension.commander_both,
                maximum_condition: choice
                    .extension
                    .maximum_condition
                    .as_ref()
                    .map(|count| {
                        let mut push = |program: &vizier_rules::Program| {
                            let id = catalog.next_program_id()?;
                            catalog.push_program(program.clone());
                            Ok::<_, CatalogError>(id)
                        };
                        let test = match &count.test {
                            crate::ModeCountTestSpec::Chooser(program) => {
                                vizier_content_magic::ModeCountTest::Chooser(push(program)?)
                            }
                            crate::ModeCountTestSpec::SourceKicked => {
                                vizier_content_magic::ModeCountTest::SourceKicked
                            }
                            crate::ModeCountTestSpec::PaidTimes(maximum) => {
                                vizier_content_magic::ModeCountTest::PaidTimes(*maximum)
                            }
                            crate::ModeCountTestSpec::Value { program, register } => {
                                vizier_content_magic::ModeCountTest::Value {
                                    program: push(program)?,
                                    register: *register,
                                }
                            }
                        };
                        Ok::<_, CatalogError>(vizier_content_magic::ModeCountCondition {
                            test,
                            minimum: count.minimum,
                            otherwise: count.otherwise,
                        })
                    })
                    .transpose()?,
                allow_repetition: choice.allow_repetition,
                weights: choice.extension.weights.clone(),
                spree_costs: choice
                    .extension
                    .spree_costs
                    .iter()
                    .map(|cost| {
                        let id = catalog.next_cost_id()?;
                        catalog.push_cost(cost.clone());
                        Ok::<CostExprId, CatalogError>(id)
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                awaken: choice
                    .extension
                    .awaken
                    .as_ref()
                    .map(|awaken| {
                        let id = catalog.next_cost_id()?;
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
                        let id = catalog.next_cost_id()?;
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
                        let id = catalog.next_cost_id()?;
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
