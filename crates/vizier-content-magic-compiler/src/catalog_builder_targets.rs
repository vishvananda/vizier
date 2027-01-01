#[allow(
    clippy::wildcard_imports,
    reason = "target lowering shares the catalog builder's private registry helpers"
)]
use super::*;
#[path = "catalog_builder_controlled_spell_targets.rs"]
mod controlled_spell;
mod bounded_zone {
    //! Lower bounded zone-card predicates through the canonical semantic registries.
    use super::{
        CatalogError, SemanticRegistries, TargetPredicate, TargetSpecPredicate, card_type_ids,
        named_card_type_ids, subtype_ids,
    };
    pub(super) fn lower(
        registries: &SemanticRegistries,
        predicate: &TargetSpecPredicate,
    ) -> Result<TargetPredicate, CatalogError> {
        Ok(match predicate {
            TargetSpecPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
                zone,
                subtypes,
            } => TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
                zone: *zone,
                subtypes: subtype_ids(registries, subtypes)?,
            },
            TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
                TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
                    zone: *zone,
                    subtypes: subtype_ids(registries, subtypes)?,
                }
            }
            TargetSpecPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
                zone,
                card_types,
                maximum_mana_value,
            } => TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
                zone: *zone,
                card_types: card_type_ids(registries, card_types)?,
                maximum_mana_value: *maximum_mana_value,
            },
            TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone,
                card_types,
                required_subtypes,
                maximum_mana_value,
            } => TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: *zone,
                card_types: named_card_type_ids(registries, card_types.names())?,
                required_subtypes: subtype_ids(registries, required_subtypes)?,
                maximum_mana_value: *maximum_mana_value,
            },
            _ => return Err(CatalogError::InvalidReference),
        })
    }
}
#[path = "catalog_builder_gift_targets.rs"]
mod gift;
#[path = "catalog_builder_numeric_target.rs"]
mod numeric;
#[path = "catalog_builder_target_union.rs"]
mod target_union;
#[path = "catalog_builder_teamwork_targets.rs"]
mod teamwork;

/// `values` names the program row of each computed bound of the groups, in
/// order (see `target_values`).
pub(super) fn target_groups(
    registries: &SemanticRegistries,
    targets: &[crate::TargetSpec],
    values: &[ProgramId],
) -> Result<Vec<TargetGroupDefinition>, CatalogError> {
    let mut values = values.iter().copied();
    targets
        .iter()
        .map(|target| {
            Ok(TargetGroupDefinition {
                maximum_source_counter: match target.count_binding {
                    crate::TargetCountBinding::Fixed
                    | crate::TargetCountBinding::ExactlyChosenX => None,
                    crate::TargetCountBinding::UpToSourceCounters(counter) => Some(counter),
                },
                minimum: target.minimum,
                maximum: target.maximum,
                predicate: target_predicate_reading(registries, &target.predicate, &mut values)?,
                distinct: target.distinct,
                chooser: match target.chooser {
                    crate::TargetChooser::AbilityControllerForEachOpponent => {
                        vizier_content_magic::TargetChooser::AbilityControllerForEachOpponent
                    }
                    crate::TargetChooser::AbilityControllerForEachPlayer => {
                        vizier_content_magic::TargetChooser::AbilityControllerForEachPlayer
                    }
                    crate::TargetChooser::AbilityController => {
                        vizier_content_magic::TargetChooser::AbilityController
                    }
                    crate::TargetChooser::OpponentChosenByAbilityController => {
                        vizier_content_magic::TargetChooser::OpponentChosenByAbilityController
                    }
                    crate::TargetChooser::EventPlayer => {
                        vizier_content_magic::TargetChooser::EventPlayer
                    }
                    crate::TargetChooser::EventObjectController => {
                        vizier_content_magic::TargetChooser::EventObjectController
                    }
                    crate::TargetChooser::DefendingPlayer => {
                        vizier_content_magic::TargetChooser::DefendingPlayer
                    }
                    crate::TargetChooser::Random => vizier_content_magic::TargetChooser::Random,
                    crate::TargetChooser::ControllerOfFirstTarget => {
                        vizier_content_magic::TargetChooser::ControllerOfFirstTarget
                    }
                },
            })
        })
        .collect()
}

/// Apply the selected mode's exact-X count without changing fixed groups.
pub(super) fn modal_x_target_groups(
    registries: &SemanticRegistries,
    targets: &[crate::TargetSpec],
    values: &[ProgramId],
) -> Result<Vec<TargetGroupDefinition>, CatalogError> {
    let mut groups = target_groups(registries, targets, values)?;
    for (target, group) in targets.iter().zip(&mut groups) {
        if target.count_binding == crate::TargetCountBinding::ExactlyChosenX {
            group.predicate = TargetPredicate::Related {
                relation: vizier_content_magic::TargetRelation::ExactCount(
                    vizier_content_magic::TargetPredicateInput::ChosenX,
                ),
                inner: Box::new(group.predicate.clone()),
            };
        }
    }
    Ok(groups)
}

fn activated_source_types(
    registries: &SemanticRegistries,
    types: &[crate::PermanentType],
) -> Result<TargetPredicate, CatalogError> {
    let card_types = card_type_ids(registries, types)?;
    if card_types.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::ActivatedAbilityFromSourceTypes(card_types))
}

/// The predicate of a consumer that reads no computed bound.
pub(super) fn target_predicate(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Result<TargetPredicate, CatalogError> {
    target_predicate_reading(registries, predicate, &mut std::iter::empty())
}

pub(super) fn target_predicate_reading(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
    values: &mut dyn Iterator<Item = ProgramId>,
) -> Result<TargetPredicate, CatalogError> {
    if matches!(
        predicate,
        TargetSpecPredicate::SourceControllerZoneCardTypes { .. }
            | TargetSpecPredicate::SourceControllerZoneCards { .. }
            | TargetSpecPredicate::SourceControllerZoneCardsWithColors { .. }
            | TargetSpecPredicate::ZoneCards { .. }
            | TargetSpecPredicate::ZonePermanentCards { .. }
            | TargetSpecPredicate::TargetPlayerZoneCards { .. }
    ) {
        return zone_card_predicate(registries, predicate);
    }
    if let Some(lowered) = teamwork::lower(registries, predicate)
        .or_else(|| gift::lower(registries, predicate))
        .or_else(|| crate::compiler_fight::target_predicate(predicate).map(Ok))
        .or_else(|| plain_target_predicate(predicate).map(Ok))
    {
        return lowered;
    }
    lower_standard_target(registries, predicate, values)
}

/// The values that the predicate of a target reads, by position.
fn target_inputs(
    registries: &SemanticRegistries,
    inputs: &[crate::TargetSpecPredicateInput],
    values: &mut dyn Iterator<Item = ProgramId>,
) -> Result<Vec<vizier_content_magic::TargetPredicateInput>, CatalogError> {
    inputs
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
                    vizier_content_magic::TargetPredicateInput::Subtype(super::registry_id(
                        &registries.subtypes,
                        subtype,
                    )?)
                }
                crate::TargetSpecPredicateInput::ChosenX => {
                    vizier_content_magic::TargetPredicateInput::ChosenX
                }
                crate::TargetSpecPredicateInput::DefendingPlayer => {
                    vizier_content_magic::TargetPredicateInput::DefendingPlayer
                }
                crate::TargetSpecPredicateInput::ControllerGraveyardSize => {
                    vizier_content_magic::TargetPredicateInput::ControllerGraveyardSize
                }
                crate::TargetSpecPredicateInput::EventObject(number) => {
                    vizier_content_magic::TargetPredicateInput::EventObject(*number)
                }
                crate::TargetSpecPredicateInput::ActivePlayer => {
                    vizier_content_magic::TargetPredicateInput::ActivePlayer
                }
                crate::TargetSpecPredicateInput::SourceSuccessor => {
                    vizier_content_magic::TargetPredicateInput::SourceSuccessor
                }
                crate::TargetSpecPredicateInput::EventSuccessor => {
                    vizier_content_magic::TargetPredicateInput::EventSuccessor
                }
                crate::TargetSpecPredicateInput::EventPlayer => {
                    vizier_content_magic::TargetPredicateInput::EventPlayer
                }
                crate::TargetSpecPredicateInput::SourceTimesKicked => {
                    vizier_content_magic::TargetPredicateInput::SourceTimesKicked
                }
                crate::TargetSpecPredicateInput::ScaledX { times, plus } => {
                    vizier_content_magic::TargetPredicateInput::ScaledX {
                        times: *times,
                        plus: *plus,
                    }
                }
                crate::TargetSpecPredicateInput::EventAmount => {
                    vizier_content_magic::TargetPredicateInput::EventAmount
                }
                crate::TargetSpecPredicateInput::Counted(value) => {
                    vizier_content_magic::TargetPredicateInput::Counted {
                        program: values.next().ok_or(CatalogError::InvalidReference)?,
                        register: value.register,
                    }
                }
            })
        })
        .collect()
}

fn lower_standard_target(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
    values: &mut dyn Iterator<Item = ProgramId>,
) -> Result<TargetPredicate, CatalogError> {
    Ok(match predicate {
        TargetSpecPredicate::SameController(inner) => TargetPredicate::SameController(Box::new(
            target_predicate_reading(registries, inner, values)?,
        )),
        TargetSpecPredicate::SameOwner(inner) => TargetPredicate::SameOwner(Box::new(
            target_predicate_reading(registries, inner, values)?,
        )),
        TargetSpecPredicate::Related { relation, inner } => {
            let relation = relation.try_map(|input| {
                target_inputs(registries, std::slice::from_ref(input), values)?
                    .pop()
                    .ok_or(CatalogError::InvalidReference)
            })?;
            TargetPredicate::Related {
                relation,
                inner: Box::new(target_predicate_reading(registries, inner, values)?),
            }
        }
        // The count takes its program row before the inputs of the predicate,
        // in the order of `computed_bounds`.
        TargetSpecPredicate::UpToCount { count, inner } => {
            let count = target_inputs(registries, std::slice::from_ref(count), values)?
                .pop()
                .ok_or(CatalogError::InvalidReference)?;
            TargetPredicate::UpToCount {
                count,
                inner: Box::new(target_predicate_reading(registries, inner, values)?),
            }
        }
        TargetSpecPredicate::KindsMatching { kinds, inputs } => TargetPredicate::KindsMatching {
            kinds: kinds.clone(),
            inputs: target_inputs(registries, inputs, values)?,
        },
        TargetSpecPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        } => TargetPredicate::ObjectMatching {
            domain: *domain,
            predicate: predicate.clone(),
            inputs: target_inputs(registries, inputs, values)?,
        },
        TargetSpecPredicate::OpponentPermanentTypes(_)
        | TargetSpecPredicate::GiftConditionalSpellTypes(_)
        | TargetSpecPredicate::TeamworkConditionalManaValue { .. } => {
            unreachable!("gift target handled above")
        }
        TargetSpecPredicate::PlayerHolding(_) => TargetPredicate::PlayerHolding {
            program: values.next().ok_or(CatalogError::InvalidReference)?,
        },
        TargetSpecPredicate::SpellSubtypes(subtypes) => TargetPredicate::SpellSubtypes(
            subtypes
                .iter()
                .map(|name| super::registry_id(&registries.subtypes, name))
                .collect::<Result<_, _>>()?,
        ),
        TargetSpecPredicate::SpellCardTypes(card_types) => {
            spell_card_types_predicate(registries, card_types)?
        }
        TargetSpecPredicate::StackObject {
            kinds,
            spell_types,
            sole,
            controller,
            source_types,
            matching,
        } => {
            let sorted = |names: &[String]| {
                let mut types = names
                    .iter()
                    .map(|card_type| registry_id(&registries.card_types, card_type))
                    .collect::<Result<Vec<_>, _>>()?;
                types.sort_by_key(|card_type| card_type.index());
                types.dedup();
                Ok::<_, CatalogError>(types)
            };
            TargetPredicate::StackObject(vizier_content_magic::StackObjectTarget {
                kinds: *kinds,
                spell_types: sorted(spell_types)?,
                sole: *sole,
                controller: *controller,
                source_types: sorted(source_types)?,
                matching: matching
                    .as_ref()
                    .map(|matching| {
                        Ok::<_, CatalogError>(vizier_content_magic::SelectionPredicateDefinition {
                            predicate: matching.predicate.clone(),
                            inputs: target_inputs(registries, &matching.inputs, values)?,
                        })
                    })
                    .transpose()?,
            })
        }
        TargetSpecPredicate::SpellCardTypesControlledBySourceController(card_types) => {
            controlled_spell::lower(registries, card_types)?
        }
        TargetSpecPredicate::SpellTargetingSourceControllerPermanent {
            card_types,
            subtypes,
        } => {
            spell_targeting_source_controller_permanent_predicate(registries, card_types, subtypes)?
        }
        TargetSpecPredicate::ActivatedAbilityFromSourceTypes(types) => {
            activated_source_types(registries, types)?
        }
        TargetSpecPredicate::PermanentTypes(types) => permanent_types_predicate(registries, types)?,
        TargetSpecPredicate::PermanentEnteredThisTurn { types, tokens_only } => {
            let card_types = card_type_ids(registries, types)?;
            if card_types.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::PermanentEnteredThisTurn {
                card_types,
                tokens_only: *tokens_only,
            }
        }
        TargetSpecPredicate::Historic => TargetPredicate::Historic,
        TargetSpecPredicate::CreatureWithAttachedAura => TargetPredicate::CreatureWithAttachedAura,
        TargetSpecPredicate::SnowLand => TargetPredicate::SnowLand,
        TargetSpecPredicate::SpellType(card_type) => {
            TargetPredicate::SpellTypes(card_type_ids(registries, &[*card_type])?)
        }
        predicate @ TargetSpecPredicate::SpellCharacteristics { .. } => {
            spell_characteristics_predicate(registries, predicate)?
        }
        TargetSpecPredicate::AttackingOrBlockingCreature => {
            TargetPredicate::AttackingOrBlockingCreature
        }
        TargetSpecPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types,
            aura,
        } => TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types: card_type_name_ids(registries, card_types)?,
            aura_subtype: aura
                .then(|| registry_id(&registries.subtypes, "Aura"))
                .transpose()?,
        },
        TargetSpecPredicate::BlockingCreature => TargetPredicate::BlockingCreature,
        TargetSpecPredicate::BlockingCreatureControlledBy(controller) => {
            blocking_creature_controlled_by(*controller)
        }
        TargetSpecPredicate::BlockedAttackingCreature => TargetPredicate::BlockedAttackingCreature,
        TargetSpecPredicate::CreatureBlockedBySource => TargetPredicate::CreatureBlockedBySource,
        TargetSpecPredicate::CreatureBlockingOrBlockedBySource => {
            TargetPredicate::CreatureBlockingOrBlockedBySource
        }
        TargetSpecPredicate::DefendingPlayerCreature => TargetPredicate::DefendingPlayerCreature,
        TargetSpecPredicate::AttackingSourceControllerCreature { excluded_keywords } => {
            let mut excluded_keywords = excluded_keywords
                .iter()
                .map(|keyword| registry_id(&registries.keywords, keyword.oracle_name()))
                .collect::<Result<Vec<_>, _>>()?;
            excluded_keywords.sort_unstable();
            excluded_keywords.dedup();
            TargetPredicate::AttackingSourceControllerCreature { excluded_keywords }
        }
        TargetSpecPredicate::DefendingPlayerPermanentTypes(types) => {
            let card_types = card_type_ids(registries, types)?;
            if card_types.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::DefendingPlayerPermanentTypes(card_types)
        }
        TargetSpecPredicate::TappedCreatureControlledBy(controller) => {
            TargetPredicate::TappedCreatureControlledBy(target_controller_relation(*controller))
        }
        TargetSpecPredicate::UntappedCreatureControlledBy(controller) => {
            TargetPredicate::UntappedCreatureControlledBy(target_controller_relation(*controller))
        }
        TargetSpecPredicate::CreaturePowerAtMost(maximum) => {
            TargetPredicate::CreaturePowerAtMost(*maximum)
        }
        TargetSpecPredicate::CreaturePowerToughness { power, toughness } => {
            TargetPredicate::CreaturePowerToughness {
                power: *power,
                toughness: *toughness,
            }
        }
        TargetSpecPredicate::CreatureToughnessAtMost {
            maximum,
            controller,
        } => creature_toughness_predicate(*maximum, *controller),
        TargetSpecPredicate::PermanentColor(color) => {
            TargetPredicate::PermanentColors(vec![*color])
        }
        TargetSpecPredicate::PermanentColors(colors) => {
            TargetPredicate::PermanentColors(distinct_colors(colors)?)
        }
        TargetSpecPredicate::PermanentTypeColors { card_types, colors } => {
            let card_types = card_type_ids(registries, card_types)?;
            let colors = canonical_colors(colors)?;
            if card_types.is_empty() || colors.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::PermanentTypeColors { card_types, colors }
        }
        TargetSpecPredicate::PermanentSubtype(subtype) => {
            TargetPredicate::PermanentSubtypes(vec![registry_id(&registries.subtypes, subtype)?])
        }
        TargetSpecPredicate::PermanentSubtypes(subtypes) => {
            permanent_subtypes_predicate(registries, subtypes)?
        }
        TargetSpecPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        } => target_union::lower(registries, card_types, subtypes)?,
        TargetSpecPredicate::PermanentWithoutSubtype(subtype) => {
            TargetPredicate::PermanentWithoutSubtypes(vec![registry_id(
                &registries.subtypes,
                subtype,
            )?])
        }
        TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(subtype) => {
            TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(vec![registry_id(
                &registries.subtypes,
                subtype,
            )?])
        }
        predicate @ TargetSpecPredicate::PermanentCharacteristics { .. } => {
            permanent_characteristics_predicate(registries, predicate)?
        }
        TargetSpecPredicate::WhiteEnchantmentWithoutCumulativeUpkeep => {
            TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep
        }
        TargetSpecPredicate::PermanentWithoutKeyword {
            required_types,
            keyword,
        } => TargetPredicate::PermanentWithoutKeyword {
            required_types: card_type_ids(registries, required_types)?,
            keyword: registry_id(&registries.keywords, keyword.oracle_name())?,
        },
        TargetSpecPredicate::SourceControllerPermanentTypes(types) => {
            let card_types = card_type_ids(registries, types)?;
            if card_types.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::SourceControllerPermanentTypes(card_types)
        }
        predicate @ (TargetSpecPredicate::PermanentAttachedToTypes { .. }
        | TargetSpecPredicate::PermanentAttachedToTypesByController { .. }) => {
            attachment_predicate(registries, predicate)?
        }
        TargetSpecPredicate::PermanentTypesMatchingTarget {
            target_group,
            matching_types,
        } => {
            let matching_types = card_type_ids(registries, matching_types)?;
            if matching_types.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::PermanentTypesMatchingTarget {
                target_group: *target_group,
                matching_types,
            }
        }
        TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(types) => {
            let card_types = card_type_ids(registries, types)?;
            if card_types.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types)
        }
        TargetSpecPredicate::PermanentOtherThanTarget { target_group } => {
            TargetPredicate::PermanentOtherThanTarget {
                target_group: *target_group,
            }
        }
        TargetSpecPredicate::PermanentTypesOtherThanTarget {
            target_group,
            card_types,
        } => {
            let card_types = card_type_ids(registries, card_types)?;
            if card_types.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            TargetPredicate::PermanentTypesOtherThanTarget {
                target_group: *target_group,
                card_types,
            }
        }
        TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget { .. } => unreachable!(),
        predicate @ (TargetSpecPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
            ..
        }
        | TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetSpecPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            ..
        }
        | TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            ..
        }) => bounded_zone::lower(registries, predicate)?,
        TargetSpecPredicate::ObjectNumericComparison(comparison) => {
            numeric::target(registries, comparison)?
        }
        TargetSpecPredicate::SpellColors(colors) => {
            TargetPredicate::SpellColors(distinct_colors(colors)?)
        }
        TargetSpecPredicate::SpellOrPermanentColor(color) => {
            TargetPredicate::SpellOrPermanentColors(vec![*color])
        }
        TargetSpecPredicate::SpellOrPermanentColorConditional(color) => {
            TargetPredicate::SpellOrPermanentColorsConditional(vec![*color])
        }
        TargetSpecPredicate::SpellOrCreatureColor(color) => {
            TargetPredicate::SpellOrCreatureColors(vec![*color])
        }
        _ => unreachable!("plain target predicates are handled before catalog lowering"),
    })
}

fn plain_target_predicate(predicate: &TargetSpecPredicate) -> Option<TargetPredicate> {
    Some(match predicate {
        TargetSpecPredicate::SourceControllerLibraryCardWithSourceManaValue => {
            TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
        }
        TargetSpecPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => {
            TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue
        }
        TargetSpecPredicate::ActivatedOrTriggeredAbility => {
            TargetPredicate::ActivatedOrTriggeredAbility
        }

        TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate => {
            TargetPredicate::SourceControllerGraveyardCreatureWithMutate
        }
        TargetSpecPredicate::CapturedCombatDamageGraveyardSpell => {
            TargetPredicate::CapturedCombatDamageGraveyardSpell
        }
        TargetSpecPredicate::CapturedDamageRecipientCreature => {
            TargetPredicate::CapturedDamageRecipientCreature
        }
        TargetSpecPredicate::Any => TargetPredicate::Any,
        TargetSpecPredicate::Player => TargetPredicate::Player,
        TargetSpecPredicate::CreatureOrPlaneswalker => TargetPredicate::CreatureOrPlaneswalker,
        TargetSpecPredicate::PlayerOrPlaneswalker => TargetPredicate::PlayerOrPlaneswalker,
        TargetSpecPredicate::PlayerAttackedThisTurn => TargetPredicate::PlayerAttackedThisTurn,
        TargetSpecPredicate::OpponentPlayer => TargetPredicate::OpponentPlayer,
        TargetSpecPredicate::OpponentPlayerOrPlaneswalker => {
            TargetPredicate::OpponentPlayerOrPlaneswalker
        }
        TargetSpecPredicate::Spell => TargetPredicate::Spell,
        TargetSpecPredicate::Permanent => TargetPredicate::Permanent,
        TargetSpecPredicate::NonCommanderCreature => TargetPredicate::NonCommanderCreature,
        TargetSpecPredicate::PermanentNotEnchanted => TargetPredicate::PermanentNotEnchanted,
        TargetSpecPredicate::FaceDownCreature => TargetPredicate::FaceDownCreature,
        TargetSpecPredicate::SnowLand => TargetPredicate::SnowLand,
        TargetSpecPredicate::SpellWithSingleTarget => TargetPredicate::SpellWithSingleTarget,
        TargetSpecPredicate::SpellNoncreature => TargetPredicate::SpellNoncreature,
        TargetSpecPredicate::SpellWithSingleTargetAtChosenXHalfManaValue => {
            TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
        }
        TargetSpecPredicate::AttackingOrBlockingCreature => {
            TargetPredicate::AttackingOrBlockingCreature
        }
        TargetSpecPredicate::BlockingCreature => TargetPredicate::BlockingCreature,
        TargetSpecPredicate::BlockingCreatureControlledBy(controller) => {
            blocking_creature_controlled_by(*controller)
        }
        TargetSpecPredicate::BlockedAttackingCreature => TargetPredicate::BlockedAttackingCreature,
        TargetSpecPredicate::CreatureBlockedBySource => TargetPredicate::CreatureBlockedBySource,
        TargetSpecPredicate::CreatureBlockingOrBlockedBySource => {
            TargetPredicate::CreatureBlockingOrBlockedBySource
        }
        TargetSpecPredicate::CreatureDealtDamageThisTurn => {
            TargetPredicate::CreatureDealtDamageThisTurn
        }
        TargetSpecPredicate::DefendingPlayerCreature => TargetPredicate::DefendingPlayerCreature,
        TargetSpecPredicate::TappedCreature => TargetPredicate::TappedCreature,
        TargetSpecPredicate::SpellTargetingSource => TargetPredicate::SpellTargetingSource,
        TargetSpecPredicate::SpellOrPermanent => TargetPredicate::SpellOrPermanent,
        TargetSpecPredicate::AnteCard => TargetPredicate::AnteCard,
        _ => return None,
    })
}

fn blocking_creature_controlled_by(
    controller: crate::TargetSpecControllerRelation,
) -> TargetPredicate {
    TargetPredicate::BlockingCreatureControlledBy(target_controller_relation(controller))
}

fn spell_characteristics_predicate(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Result<TargetPredicate, CatalogError> {
    let TargetSpecPredicate::SpellCharacteristics {
        required_types,
        source_controller_only,
        excluding_abilities_from_other_sources,
    } = predicate
    else {
        unreachable!("called only for spell-characteristics targets");
    };
    let excluded = excluding_abilities_from_other_sources
        .as_ref()
        .map(|(card_type, name)| {
            Ok::<_, CatalogError>(vizier_content_magic::TargetingAbilitySource {
                card_type: registry_id(&registries.card_types, card_type.oracle_name())?,
                name: Some(registry_id(&registries.card_names, name)?),
            })
        })
        .transpose()?;
    Ok(TargetPredicate::SpellCharacteristics {
        required_types: card_type_ids(registries, required_types)?,
        controller: if *source_controller_only {
            TargetControllerRelation::SourceController
        } else {
            TargetControllerRelation::Any
        },
        excluding_abilities_from_other_sources: excluded,
    })
}

fn attachment_predicate(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Result<TargetPredicate, CatalogError> {
    let (TargetSpecPredicate::PermanentAttachedToTypes {
        required_subtypes,
        attached_to_types,
    }
    | TargetSpecPredicate::PermanentAttachedToTypesByController {
        required_subtypes,
        attached_to_types,
        ..
    }) = predicate
    else {
        unreachable!("called only for attachment targets");
    };
    let mut required_subtypes = required_subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    required_subtypes.sort_by_key(|subtype| subtype.index());
    required_subtypes.dedup();
    let attached_to_types = card_type_ids(registries, attached_to_types)?;
    if required_subtypes.is_empty() || attached_to_types.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(match predicate {
        TargetSpecPredicate::PermanentAttachedToTypes { .. } => {
            TargetPredicate::PermanentAttachedToTypes {
                required_subtypes,
                attached_to_types,
            }
        }
        TargetSpecPredicate::PermanentAttachedToTypesByController { controller, .. } => {
            TargetPredicate::PermanentAttachedToTypesByController {
                required_subtypes,
                attached_to_types,
                controller: target_controller_relation(*controller),
            }
        }
        _ => unreachable!("called only for attachment targets"),
    })
}

pub(super) fn target_predicate_preserving_subtype_order(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Result<TargetPredicate, CatalogError> {
    match predicate {
        TargetSpecPredicate::PermanentSubtypes(subtypes) => {
            permanent_subtypes_predicate_preserving_order(registries, subtypes)
        }
        _ => target_predicate(registries, predicate),
    }
}

fn spell_card_types_predicate(
    registries: &SemanticRegistries,
    card_types: &[String],
) -> Result<TargetPredicate, CatalogError> {
    let mut card_types = card_types
        .iter()
        .map(|card_type| registry_id(&registries.card_types, card_type))
        .collect::<Result<Vec<_>, _>>()?;
    card_types.sort_by_key(|card_type| card_type.index());
    card_types.dedup();
    if card_types.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::SpellTypes(card_types))
}

fn spell_targeting_source_controller_permanent_predicate(
    registries: &SemanticRegistries,
    card_types: &[String],
    subtypes: &[String],
) -> Result<TargetPredicate, CatalogError> {
    let mut card_types = card_types
        .iter()
        .map(|card_type| registry_id(&registries.card_types, card_type))
        .collect::<Result<Vec<_>, _>>()?;
    card_types.sort_by_key(|card_type| card_type.index());
    card_types.dedup();
    let mut subtypes = subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    subtypes.sort_by_key(|subtype| subtype.index());
    subtypes.dedup();
    if card_types.is_empty() && subtypes.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::SpellTargetingSourceControllerPermanent {
        card_types,
        subtypes,
    })
}

/// Registers the zone-card predicates, which share a zone and card-type list.
fn zone_card_predicate(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Result<TargetPredicate, CatalogError> {
    Ok(match predicate {
        TargetSpecPredicate::SourceControllerZoneCardTypes { zone, card_types } => {
            TargetPredicate::SourceControllerZoneCards {
                zone: *zone,
                card_types: named_card_type_ids(registries, card_types.iter().map(String::as_str))?,
            }
        }
        TargetSpecPredicate::SourceControllerZoneCards { zone, card_types } => {
            TargetPredicate::SourceControllerZoneCards {
                zone: *zone,
                card_types: card_type_ids(registries, card_types)?,
            }
        }
        TargetSpecPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => TargetPredicate::SourceControllerZoneCardsWithColors {
            zone: *zone,
            card_types: card_type_ids(registries, card_types)?,
            colors: colors.clone(),
        },
        TargetSpecPredicate::ZoneCards {
            zone,
            card_types,
            required_supertypes,
            required_subtypes,
        } => TargetPredicate::ZoneCards {
            zone: *zone,
            card_types: card_type_ids(registries, card_types)?,
            required_supertypes: supertype_ids(registries, required_supertypes)?,
            required_subtypes: subtype_ids(registries, required_subtypes)?,
        },
        TargetSpecPredicate::ZonePermanentCards {
            zone,
            required_subtypes,
        } => TargetPredicate::ZoneCards {
            zone: *zone,
            card_types: named_card_type_ids(
                registries,
                vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES,
            )?,
            required_supertypes: Vec::new(),
            required_subtypes: subtype_ids(registries, required_subtypes)?,
        },
        TargetSpecPredicate::TargetPlayerZoneCards {
            zone,
            card_types,
            player_target_group,
        } => TargetPredicate::TargetPlayerZoneCards {
            zone: *zone,
            card_types: card_type_ids(registries, card_types)?,
            player_target_group: *player_target_group,
        },
        _ => unreachable!("zone-card predicate builder received another predicate"),
    })
}

fn creature_toughness_predicate(
    maximum: i64,
    controller: crate::TargetSpecControllerRelation,
) -> TargetPredicate {
    TargetPredicate::CreatureToughnessAtMost {
        maximum,
        controller: target_controller_relation(controller),
    }
}

fn target_controller_relation(
    controller: crate::TargetSpecControllerRelation,
) -> TargetControllerRelation {
    match controller {
        crate::TargetSpecControllerRelation::Any => TargetControllerRelation::Any,
        crate::TargetSpecControllerRelation::SourceController => {
            TargetControllerRelation::SourceController
        }
        crate::TargetSpecControllerRelation::OpponentOfSourceController => {
            TargetControllerRelation::OpponentOfSourceController
        }
        crate::TargetSpecControllerRelation::NotSourceController => {
            TargetControllerRelation::NotSourceController
        }
        crate::TargetSpecControllerRelation::ControllerControlsBasicLand(land_type) => {
            TargetControllerRelation::ControllerControlsBasicLand(land_type)
        }
    }
}

fn permanent_types_predicate(
    registries: &SemanticRegistries,
    permanent_types: &[PermanentType],
) -> Result<TargetPredicate, CatalogError> {
    let card_types = card_type_ids(registries, permanent_types)?;
    if card_types.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::PermanentTypes(card_types))
}

fn permanent_subtypes_predicate(
    registries: &SemanticRegistries,
    subtypes: &[String],
) -> Result<TargetPredicate, CatalogError> {
    let mut subtypes = subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    subtypes.sort_by_key(|subtype| subtype.index());
    subtypes.dedup();
    if subtypes.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::PermanentSubtypes(subtypes))
}

fn permanent_subtypes_predicate_preserving_order(
    registries: &SemanticRegistries,
    subtypes: &[String],
) -> Result<TargetPredicate, CatalogError> {
    let mut subtypes = subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    subtypes.dedup();
    if subtypes.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::PermanentSubtypes(subtypes))
}

pub(super) fn card_type_ids(
    registries: &SemanticRegistries,
    permanent_types: &[PermanentType],
) -> Result<Vec<crate::CardTypeId>, CatalogError> {
    named_card_type_ids(
        registries,
        permanent_types.iter().map(|value| value.oracle_name()),
    )
}

/// The permanent types of a targeted permanent. No type names every
/// permanent, a battle too.
pub(super) fn targeted_permanent_type_ids(
    registries: &SemanticRegistries,
    permanent_types: &[PermanentType],
) -> Result<Vec<crate::CardTypeId>, CatalogError> {
    if !permanent_types.is_empty() {
        return card_type_ids(registries, permanent_types);
    }
    // A pack registers only the card types that it holds, so a type with no
    // identifier has no card in it.
    let present = [
        "Artifact",
        "Battle",
        "Creature",
        "Enchantment",
        "Land",
        "Planeswalker",
    ]
    .into_iter()
    .filter(|name| registries.card_types.id_for(name).is_some());
    named_card_type_ids(registries, present)
}

fn named_card_type_ids<'a>(
    registries: &SemanticRegistries,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<crate::CardTypeId>, CatalogError> {
    let mut card_types = names
        .into_iter()
        .map(|value| registry_id(&registries.card_types, value))
        .collect::<Result<Vec<_>, _>>()?;
    card_types.sort_by_key(|value| value.index());
    card_types.dedup();
    Ok(card_types)
}

fn card_type_name_ids(
    registries: &SemanticRegistries,
    card_types: &[String],
) -> Result<Vec<crate::CardTypeId>, CatalogError> {
    let card_types = named_card_type_ids(registries, card_types.iter().map(String::as_str))?;
    if card_types.is_empty() {
        return Err(CatalogError::InvalidReference);
    }
    Ok(card_types)
}

fn subtype_ids(
    registries: &SemanticRegistries,
    subtypes: &[String],
) -> Result<Vec<crate::SubtypeId>, CatalogError> {
    let mut ids = subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort_by_key(|subtype| subtype.index());
    ids.dedup();
    Ok(ids)
}

fn supertype_ids(
    registries: &SemanticRegistries,
    supertypes: &[String],
) -> Result<Vec<crate::SupertypeId>, CatalogError> {
    let mut ids = supertypes
        .iter()
        .map(|supertype| registry_id(&registries.supertypes, supertype))
        .collect::<Result<Vec<_>, _>>()?;
    ids.sort_by_key(|supertype| supertype.index());
    ids.dedup();
    Ok(ids)
}

fn canonical_colors(colors: &[ManaColor]) -> Result<Vec<ManaColor>, CatalogError> {
    let mut colors = colors.to_vec();
    colors.sort_unstable();
    colors.dedup();
    if colors.contains(&ManaColor::Colorless) {
        return Err(CatalogError::InvalidReference);
    }
    Ok(colors)
}

/// Keeps a color list in its authored order, which rules text preserves.
fn distinct_colors(colors: &[ManaColor]) -> Result<Vec<ManaColor>, CatalogError> {
    if colors.is_empty()
        || colors.contains(&ManaColor::Colorless)
        || colors
            .iter()
            .enumerate()
            .any(|(index, color)| colors[..index].contains(color))
    {
        return Err(CatalogError::InvalidReference);
    }
    Ok(colors.to_vec())
}

fn permanent_characteristics_predicate(
    registries: &SemanticRegistries,
    predicate: &TargetSpecPredicate,
) -> Result<TargetPredicate, CatalogError> {
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    } = predicate
    else {
        return Err(CatalogError::InvalidReference);
    };
    let required_types = card_type_ids(registries, required_types)?;
    let mut required_supertypes = required_supertypes
        .iter()
        .map(|supertype| registry_id(&registries.supertypes, supertype))
        .collect::<Result<Vec<_>, _>>()?;
    required_supertypes.sort_unstable();
    required_supertypes.dedup();
    let mut required_subtypes = required_subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    required_subtypes.sort_unstable();
    required_subtypes.dedup();
    let mut required_keywords = required_keywords
        .iter()
        .map(|keyword| registry_id(&registries.keywords, keyword.oracle_name()))
        .collect::<Result<Vec<_>, _>>()?;
    required_keywords.sort_unstable();
    required_keywords.dedup();
    let required_colors = canonical_colors(required_colors)?;
    let excluded_types = card_type_ids(registries, excluded_types)?;
    let excluded_colors = canonical_colors(excluded_colors)?;
    let mut excluded_supertypes = excluded_supertypes
        .iter()
        .map(|supertype| registry_id(&registries.supertypes, supertype))
        .collect::<Result<Vec<_>, _>>()?;
    excluded_supertypes.sort_unstable();
    excluded_supertypes.dedup();
    let mut excluded_subtypes = excluded_subtypes
        .iter()
        .map(|subtype| registry_id(&registries.subtypes, subtype))
        .collect::<Result<Vec<_>, _>>()?;
    excluded_subtypes.sort_unstable();
    excluded_subtypes.dedup();
    let mut excluded_keywords = excluded_keywords
        .iter()
        .map(|keyword| registry_id(&registries.keywords, keyword.oracle_name()))
        .collect::<Result<Vec<_>, _>>()?;
    excluded_keywords.sort_unstable();
    excluded_keywords.dedup();
    if (required_types.is_empty()
        && required_supertypes.is_empty()
        && required_colors.is_empty()
        && required_subtypes.is_empty()
        && required_keywords.is_empty()
        && excluded_types.is_empty()
        && excluded_colors.is_empty()
        && excluded_supertypes.is_empty()
        && excluded_subtypes.is_empty()
        && excluded_keywords.is_empty()
        && *controller == crate::TargetSpecControllerRelation::Any
        && *owner == crate::TargetSpecOwnerRelation::Any
        && !*nontoken
        && attacking.is_none()
        && !*exclude_source
        && comparisons.is_empty())
        || (required_types.len() == 1
            && required_supertypes.is_empty()
            && required_subtypes.is_empty()
            && required_keywords.is_empty()
            && required_colors.is_empty()
            && excluded_types.is_empty()
            && excluded_colors.is_empty()
            && excluded_supertypes.is_empty()
            && excluded_subtypes.is_empty()
            && excluded_keywords.is_empty()
            && *controller == crate::TargetSpecControllerRelation::Any
            && *owner == crate::TargetSpecOwnerRelation::Any
            && !*nontoken
            && attacking.is_none()
            && !*exclude_source
            && comparisons.is_empty())
    {
        return Err(CatalogError::InvalidReference);
    }
    Ok(TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller: target_controller_relation(*controller),
        owner: match owner {
            crate::TargetSpecOwnerRelation::Any => TargetOwnerRelation::Any,
            crate::TargetSpecOwnerRelation::SourceController => {
                TargetOwnerRelation::SourceController
            }
            crate::TargetSpecOwnerRelation::OpponentOfSourceController => {
                TargetOwnerRelation::OpponentOfSourceController
            }
        },
        nontoken: *nontoken,
        attacking: *attacking,
        exclude_source: *exclude_source,
        comparisons: comparisons
            .iter()
            .map(|comparison| TargetCharacteristicComparison {
                target: match comparison.target {
                    crate::TargetSpecCharacteristic::Power => TargetCharacteristic::Power,
                    crate::TargetSpecCharacteristic::Toughness => TargetCharacteristic::Toughness,
                },
                comparison: match comparison.comparison {
                    crate::TargetSpecComparison::LessThan => TargetComparison::LessThan,
                    crate::TargetSpecComparison::LessThanOrEqual => {
                        TargetComparison::LessThanOrEqual
                    }
                    crate::TargetSpecComparison::Equal => TargetComparison::Equal,
                    crate::TargetSpecComparison::GreaterThanOrEqual => {
                        TargetComparison::GreaterThanOrEqual
                    }
                },
                source: match comparison.source {
                    crate::TargetSpecCharacteristic::Power => TargetCharacteristic::Power,
                    crate::TargetSpecCharacteristic::Toughness => TargetCharacteristic::Toughness,
                },
            })
            .collect(),
    })
}
