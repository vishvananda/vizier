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
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Behold {
                subtype,
                or_pay,
                grants_flash,
            }) => Ok(AdditionalCostDefinition::Behold {
                subtype: super::registry_id(&registries.subtypes, subtype)?,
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
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::Blight(amount)) => {
                Ok(AdditionalCostDefinition::Blight(*amount))
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExertSource) => {
                Ok(AdditionalCostDefinition::ExertSource)
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::TapAttachedPermanent) => {
                Ok(AdditionalCostDefinition::TapAttachedPermanent)
            }
            AdditionalCostSpec::Extension(crate::AdditionalCostExtension::DiscardChosenCard) => {
                Ok(AdditionalCostDefinition::DiscardChosenCard)
            }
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
                crate::AdditionalCostExtension::ExileCardsFromYourGraveyard { count },
            ) => Ok(AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                count: *count,
                exclude_source: false,
            }),
            AdditionalCostSpec::PayLife(amount) => {
                Ok(AdditionalCostDefinition::PayLife(amount.clone()))
            }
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
