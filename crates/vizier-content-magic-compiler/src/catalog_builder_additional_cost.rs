use vizier_content_magic::{AdditionalCostDefinition, CatalogError, SemanticRegistries};

use super::targets::{card_type_ids, target_predicate, target_predicate_preserving_subtype_order};
use crate::{AbilitySpec, AdditionalCostSpec};

pub(super) fn additional_cost_definitions(
    spec: &AbilitySpec,
    registries: &SemanticRegistries,
) -> Result<Vec<AdditionalCostDefinition>, CatalogError> {
    lower_costs(&spec.additional_costs, registries)
}

pub(crate) fn lower_costs(
    costs: &[AdditionalCostSpec],
    registries: &SemanticRegistries,
) -> Result<Vec<AdditionalCostDefinition>, CatalogError> {
    costs
        .iter()
        .map(|cost| match cost {
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Counted {
                each,
                amount,
                reduces,
            }) => {
                let mut each = lower_costs(std::slice::from_ref(each), registries)?;
                Ok(AdditionalCostDefinition::Counted {
                    each: Box::new(each.pop().ok_or(CatalogError::InvalidReference)?),
                    amount: *amount,
                    reduces: *reduces,
                })
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::CollectEvidence(
                requirement,
            )) => Ok(AdditionalCostDefinition::CollectEvidence(*requirement)),
            AdditionalCostSpec::PutSourceCounters { counter, count } => {
                Ok(AdditionalCostDefinition::PutSourceCounters {
                    counter: *counter,
                    count: *count,
                })
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Flash(mana)) => {
                Ok(AdditionalCostDefinition::Flash(mana.clone()))
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ForecastReveal {
                creature_word,
            }) => Ok(AdditionalCostDefinition::ForecastReveal {
                creature_word: *creature_word,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Waterbend(amount)) => {
                Ok(AdditionalCostDefinition::Waterbend(*amount))
            }
            AdditionalCostSpec::RemoveSourceCounters { counter, count } => {
                Ok(AdditionalCostDefinition::RemoveSourceCounters {
                    counter: *counter,
                    count: count.clone(),
                })
            }
            AdditionalCostSpec::RemoveCounters {
                selection,
                counter,
                minimum,
            } => Ok(AdditionalCostDefinition::RemoveCounters {
                predicate: target_predicate(registries, selection)?,
                counter: *counter,
                minimum: *minimum,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardMatching {
                count,
                object,
            }) => Ok(AdditionalCostDefinition::DiscardMatching {
                count: *count,
                object: super::programs::selection_predicate(registries, Some(object))?
                    .ok_or(CatalogError::InvalidReference)?,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::RemoveCountersExact {
                    predicate,
                    counter,
                    count,
                },
            ) => Ok(AdditionalCostDefinition::RemoveCountersExact {
                predicate: target_predicate(registries, predicate)?,
                counter: *counter,
                count: *count,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::MoveLibraryTop {
                count,
                destination,
            }) => Ok(AdditionalCostDefinition::MoveLibraryTop {
                count: *count,
                destination: *destination,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::RemoveAnyCounters {
                predicate,
                count,
            }) => Ok(AdditionalCostDefinition::RemoveAnyCounters {
                predicate: target_predicate(registries, predicate)?,
                count: *count,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Alternatives {
                permanent,
                discard,
                otherwise,
            }) => alternatives(
                registries,
                permanent.as_ref(),
                discard.as_ref(),
                otherwise.as_ref(),
            ),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Behold {
                quality,
                or_pay,
                grants_flash,
                hand_only,
                exiled,
            }) => Ok(AdditionalCostDefinition::Behold {
                hand_only: *hand_only,
                exiled: *exiled,
                quality: lower_behold_quality(quality, registries)?,
                or_pay: *or_pay,
                grants_flash: *grants_flash,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::CraftMaterials(
                recipe,
            )) => Ok(AdditionalCostDefinition::CraftMaterials(
                crate::compiler_craft::lower_recipe(recipe, registries)?,
            )),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::RevealSourceReturnUnblockedAttacker,
            ) => Ok(AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker),
            AdditionalCostSpec::Sacrifice(predicate) => {
                Ok(AdditionalCostDefinition::SacrificePermanent(
                    target_predicate(registries, predicate)?,
                ))
            }
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAttachedCreature,
            ) => Ok(AdditionalCostDefinition::SacrificeAttachedCreature),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanentWithManaValue {
                    predicate,
                    mana_value,
                },
            ) => Ok(AdditionalCostDefinition::SacrificePermanentWithManaValue {
                predicate: target_predicate(registries, predicate)?,
                mana_value: mana_value.clone(),
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanentOrPayMana { predicate, mana },
            ) => Ok(AdditionalCostDefinition::SacrificePermanentOrPayMana {
                predicate: target_predicate(registries, predicate)?,
                mana: mana.clone(),
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanentOrPay { predicate, amount },
            ) => Ok(AdditionalCostDefinition::SacrificePermanentOrPay {
                predicate: target_predicate(registries, predicate)?,
                amount: *amount,
            }),
            AdditionalCostSpec::Exile(predicate) => Ok(AdditionalCostDefinition::ExilePermanent(
                target_predicate(registries, predicate)?,
            )),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAnotherPermanent(predicate),
            ) => Ok(AdditionalCostDefinition::SacrificeAnotherPermanent(
                target_predicate_preserving_subtype_order(registries, predicate)?,
            )),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanents { predicate, count },
            ) => Ok(AdditionalCostDefinition::SacrificePermanents {
                predicate: target_predicate(registries, predicate)?,
                count: *count,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::SacrificeAnyNumber(
                predicate,
            )) => Ok(AdditionalCostDefinition::SacrificeAnyNumber(
                target_predicate(registries, predicate)?,
            )),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ReturnPermanentsToHand { predicate, count },
            ) => Ok(AdditionalCostDefinition::ReturnPermanentsToHand {
                predicate: target_predicate(registries, predicate)?,
                count: count.clone(),
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::BlightX) => {
                Ok(AdditionalCostDefinition::BlightX)
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Blight(amount)) => {
                Ok(AdditionalCostDefinition::Blight(*amount))
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExertSource) => {
                Ok(AdditionalCostDefinition::ExertSource)
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::TapAttachedPermanent) => {
                Ok(AdditionalCostDefinition::TapAttachedPermanent)
            }
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::EachOtherPlayerGainsLife(amount),
            ) => Ok(AdditionalCostDefinition::EachOtherPlayerGainsLife(*amount)),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardHand) => {
                Ok(AdditionalCostDefinition::DiscardHand)
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardChosenCard) => {
                Ok(AdditionalCostDefinition::DiscardChosenCard)
            }
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::PutHandCardOnLibraryTop,
            ) => Ok(AdditionalCostDefinition::PutHandCardOnLibraryTop),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardPermanentsOfType {
                    count,
                    permanent_type,
                },
            ) => Ok(AdditionalCostDefinition::DiscardPermanentsOfType {
                count: *count,
                permanent_type: *permanent_type,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeTokenSubtype(subtype),
            ) => Ok(AdditionalCostDefinition::SacrificeTokenSubtype(
                super::registry_id(&registries.subtypes, subtype)?,
            )),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileXCardsFromYourGraveyard,
            ) => Ok(AdditionalCostDefinition::ExileXCardsFromYourGraveyard),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardXCards(
                permanent_type,
            )) => Ok(AdditionalCostDefinition::DiscardXCards(*permanent_type)),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileCardsFromSingleGraveyard {
                    count,
                    permanent_types,
                },
            ) => Ok(AdditionalCostDefinition::ExileCardsFromSingleGraveyard {
                count: *count,
                card_types: card_type_ids(registries, permanent_types)?,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileTopCardOfYourGraveyard,
            ) => Ok(AdditionalCostDefinition::ExileTopCardOfYourGraveyard),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileTopTypedCardOfYourGraveyard(card_type),
            ) => Ok(AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(
                super::registry_id(&registries.card_types, card_type.oracle_name())?,
            )),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileTopColoredCardsFromYourGraveyard {
                    count,
                    color,
                    exclude_source,
                },
            ) => lower_exile_top_colored(*count, *color, *exclude_source),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::GraveyardCardsToLibraryBottom { count, source },
            ) => Ok(AdditionalCostDefinition::GraveyardCardsToLibraryBottom {
                count: *count,
                source: *source,
            }),
            AdditionalCostSpec::Extension(
                extension @ (crate::AdditionalCostExtension::SacrificeGrantingObject
                | crate::AdditionalCostExtension::UnattachGrantingObject
                | crate::AdditionalCostExtension::TapGrantingObject
                | crate::AdditionalCostExtension::ExileGrantingObject),
            ) => Ok(granting_object_cost(extension)),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::PutOpponentExiledCardIntoGraveyard,
            ) => Ok(AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard),
            crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::PutExiledWithSourceIntoGraveyard { creature },
            ) => Ok(AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard {
                creature: *creature,
            }),
            AdditionalCostSpec::Exhaust(predicate) => Ok(AdditionalCostDefinition::TapPermanent(
                target_predicate(registries, predicate)?,
            )),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::TapPermanentCount {
                count,
                predicate,
            }) => Ok(AdditionalCostDefinition::TapPermanentCount {
                count: *count,
                predicate: target_predicate(registries, predicate)?,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::UntapPermanentCount { count, predicate },
            ) => Ok(AdditionalCostDefinition::UntapPermanentCount {
                count: *count,
                predicate: target_predicate(registries, predicate)?,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapCreaturesTotalPower {
                    minimum_power,
                    exclude_source,
                },
            ) => Ok(AdditionalCostDefinition::TapCreaturesTotalPower {
                minimum_power: *minimum_power,
                exclude_source: *exclude_source,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardLastCardDrawnThisTurn,
            ) => Ok(AdditionalCostDefinition::DiscardLastCardDrawnThisTurn),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardRandomCards(
                count,
            )) => Ok(AdditionalCostDefinition::DiscardRandomCards(*count)),
            AdditionalCostSpec::GainLife { recipient, amount } => {
                Ok(AdditionalCostDefinition::GainLife {
                    recipient: target_predicate(registries, recipient)?,
                    amount: amount.clone(),
                })
            }
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ExileCardsFromYourGraveyard {
                    count,
                    card_types,
                    exclude_source,
                },
            ) => lower_exile_graveyard_cards(*count, card_types, *exclude_source, registries),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::PayPlayerCounters {
                counter,
                count,
            }) => Ok(AdditionalCostDefinition::PayPlayerCounters {
                counter: *counter,
                count: *count,
            }),
            AdditionalCostSpec::PayLife(amount) => {
                Ok(AdditionalCostDefinition::PayLife(amount.clone()))
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExileCardFromHand {
                color,
                mana_value_x,
            }) => Ok(AdditionalCostDefinition::ExileCardFromHand {
                color: *color,
                mana_value_x: *mana_value_x,
                count: 1,
            }),
            AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::RevealCardsFromHand { card, count },
            ) => Ok(AdditionalCostDefinition::RevealCardsFromHand {
                card: *card,
                count: *count,
            }),
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardCard {
                color,
                nonmatching,
            }) => Ok(AdditionalCostDefinition::DiscardCard {
                color: *color,
                nonmatching: *nonmatching,
            }),
        })
        .collect()
}

fn lower_behold_quality(
    quality: &vizier_content_magic::BeholdQuality<String>,
    registries: &SemanticRegistries,
) -> Result<vizier_content_magic::BeholdQuality, CatalogError> {
    Ok(match quality {
        vizier_content_magic::BeholdQuality::Subtype(subtype) => {
            vizier_content_magic::BeholdQuality::Subtype(super::registry_id(
                &registries.subtypes,
                subtype,
            )?)
        }
        vizier_content_magic::BeholdQuality::Creature => {
            vizier_content_magic::BeholdQuality::Creature
        }
        vizier_content_magic::BeholdQuality::CreatureOrWarped => {
            vizier_content_magic::BeholdQuality::CreatureOrWarped
        }
    })
}

fn lower_exile_top_colored(
    count: u16,
    color: crate::ManaColor,
    exclude_source: bool,
) -> Result<AdditionalCostDefinition, CatalogError> {
    if count == 0 || color == crate::ManaColor::Colorless {
        return Err(CatalogError::InvalidReference);
    }
    Ok(
        AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count,
            color,
            exclude_source,
        },
    )
}

fn lower_exile_graveyard_cards(
    count: u16,
    card_types: &[vizier_content_magic::RegionCardType],
    exclude_source: bool,
    registries: &SemanticRegistries,
) -> Result<AdditionalCostDefinition, CatalogError> {
    let mut card_types = card_types
        .iter()
        .map(|kind| super::registry_id(&registries.card_types, kind.oracle_name()))
        .collect::<Result<Vec<_>, _>>()?;
    card_types.sort_by_key(|kind| kind.index());
    card_types.dedup();
    Ok(AdditionalCostDefinition::ExileCardsFromYourGraveyard {
        count,
        card_types,
        exclude_source,
    })
}

fn alternatives(
    registries: &SemanticRegistries,
    permanent: Option<&crate::ability_spec::PermanentAlternativeSpec>,
    discard: Option<&crate::ability_spec::DiscardAlternativeSpec>,
    otherwise: Option<&crate::ability_spec::ObjectlessAlternativeSpec>,
) -> Result<AdditionalCostDefinition, CatalogError> {
    use crate::ability_spec::{
        ObjectlessAlternativeSpec as Objectless, PermanentAlternativeSpec as Permanent,
    };
    use vizier_content_magic::{DiscardAlternative, ObjectlessAlternative, PermanentAlternative};
    Ok(AdditionalCostDefinition::Alternatives {
        permanent: permanent
            .map(|permanent| {
                Ok::<_, CatalogError>(match permanent {
                    Permanent::Sacrifice(predicate) => {
                        PermanentAlternative::Sacrifice(target_predicate(registries, predicate)?)
                    }
                    Permanent::Tap(predicate) => {
                        PermanentAlternative::Tap(target_predicate(registries, predicate)?)
                    }
                    Permanent::Blight(amount) => PermanentAlternative::Blight(*amount),
                })
            })
            .transpose()?,
        discard: discard
            .map(|discard| {
                Ok::<_, CatalogError>(DiscardAlternative {
                    object: super::programs::selection_predicate(
                        registries,
                        discard.object.as_ref(),
                    )?,
                })
            })
            .transpose()?,
        otherwise: otherwise.map(|otherwise| match otherwise {
            Objectless::Mana(mana) => ObjectlessAlternative::Mana(mana.clone()),
            Objectless::Life(amount) => ObjectlessAlternative::Life(*amount),
        }),
    })
}

/// The definition of a cost that names the object which granted the ability.
fn granting_object_cost(extension: &crate::AdditionalCostExtension) -> AdditionalCostDefinition {
    if matches!(
        extension,
        crate::AdditionalCostExtension::SacrificeGrantingObject
    ) {
        AdditionalCostDefinition::SacrificeGrantingObject
    } else if matches!(
        extension,
        crate::AdditionalCostExtension::UnattachGrantingObject
    ) {
        AdditionalCostDefinition::UnattachGrantingObject
    } else if matches!(extension, crate::AdditionalCostExtension::TapGrantingObject) {
        AdditionalCostDefinition::TapGrantingObject
    } else {
        AdditionalCostDefinition::ExileGrantingObject
    }
}
