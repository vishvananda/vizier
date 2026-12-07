//! Registry references from common costs and Magic compound cost leaves.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    AdditionalCostExtension as Extension, AdditionalCostSpec, GrantedKeyword, PermanentType,
};
pub(super) fn permanent_types(cost: &AdditionalCostSpec) -> Vec<PermanentType> {
    match cost {
        AdditionalCostSpec::Extension(Extension::CraftMaterials(recipe)) => recipe
            .materials
            .iter()
            .filter_map(|material| match material {
                vizier_content_magic::craft::CraftMaterial::PermanentType(kind) => Some(*kind),
                vizier_content_magic::craft::CraftMaterial::NonlandWithActivatedAbility => {
                    Some(PermanentType::Land)
                }
                vizier_content_magic::craft::CraftMaterial::Any
                | vizier_content_magic::craft::CraftMaterial::Subtype(_) => None,
            })
            .collect(),
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::SacrificePermanentWithManaValue { predicate, .. }
            | Extension::SacrificePermanentOrPay { predicate, .. }
            | Extension::SacrificePermanentOrPayMana { predicate, .. }
            | Extension::SacrificeAnotherPermanent(predicate)
            | Extension::SacrificePermanents { predicate, .. }
            | Extension::SacrificeAnyNumber(predicate)
            | Extension::TapPermanentCount { predicate, .. }
            | Extension::UntapPermanentCount { predicate, .. }
            | Extension::ReturnPermanentsToHand { predicate, .. },
        )
        | AdditionalCostSpec::Exile(predicate)
        | AdditionalCostSpec::Exhaust(predicate) => predicate.permanent_types(),
        AdditionalCostSpec::Extension(Extension::ExileCardsFromSingleGraveyard {
            permanent_types,
            ..
        }) => permanent_types.clone(),
        AdditionalCostSpec::Extension(
            Extension::Blight(_)
            | Extension::SacrificeAttachedCreature
            | Extension::TapCreaturesTotalPower { .. },
        ) => {
            vec![crate::PermanentType::Creature]
        }
        AdditionalCostSpec::Extension(Extension::DiscardPermanentsOfType {
            permanent_type,
            ..
        }) => vec![*permanent_type],
        AdditionalCostSpec::Extension(
            Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::Behold { .. }
            | Extension::SacrificeTokenSubtype(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::DiscardCard { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_),
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}

pub(super) fn token_subtype(cost: &AdditionalCostSpec) -> Option<&str> {
    match cost {
        AdditionalCostSpec::Extension(
            Extension::Behold { subtype, .. } | Extension::SacrificeTokenSubtype(subtype),
        ) => Some(subtype.as_str()),
        AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::RemoveCounters { .. }
        | AdditionalCostSpec::Sacrifice(_)
        | AdditionalCostSpec::Extension(
            Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::CraftMaterials(_)
            | Extension::SacrificePermanentWithManaValue { .. }
            | Extension::SacrificePermanentOrPay { .. }
            | Extension::SacrificePermanentOrPayMana { .. }
            | Extension::SacrificeAnotherPermanent(_)
            | Extension::SacrificePermanents { .. }
            | Extension::SacrificeAnyNumber(_)
            | Extension::SacrificeAttachedCreature
            | Extension::ReturnPermanentsToHand { .. }
            | Extension::ExileCardsFromSingleGraveyard { .. }
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::TapPermanentCount { .. }
            | Extension::UntapPermanentCount { .. }
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_),
        )
        | AdditionalCostSpec::Exile(_)
        | AdditionalCostSpec::Exhaust(_)
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => None,
    }
}

pub(super) fn subtypes(cost: &AdditionalCostSpec) -> Vec<&str> {
    match cost {
        AdditionalCostSpec::Extension(Extension::CraftMaterials(recipe)) => recipe
            .materials
            .iter()
            .filter_map(|material| match material {
                vizier_content_magic::craft::CraftMaterial::Subtype(name) => Some(name.as_str()),
                vizier_content_magic::craft::CraftMaterial::Any
                | vizier_content_magic::craft::CraftMaterial::PermanentType(_)
                | vizier_content_magic::craft::CraftMaterial::NonlandWithActivatedAbility => None,
            })
            .collect(),
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::SacrificePermanentWithManaValue { predicate, .. }
            | Extension::SacrificePermanentOrPay { predicate, .. }
            | Extension::SacrificePermanentOrPayMana { predicate, .. }
            | Extension::SacrificeAnotherPermanent(predicate)
            | Extension::SacrificePermanents { predicate, .. }
            | Extension::SacrificeAnyNumber(predicate)
            | Extension::ReturnPermanentsToHand { predicate, .. }
            | Extension::TapPermanentCount { predicate, .. }
            | Extension::UntapPermanentCount { predicate, .. },
        )
        | AdditionalCostSpec::Exile(predicate)
        | AdditionalCostSpec::Exhaust(predicate) => predicate.subtypes(),
        AdditionalCostSpec::Extension(
            Extension::ExileCardsFromSingleGraveyard { .. }
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::Behold { .. }
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_),
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}

pub(super) fn supertypes(cost: &AdditionalCostSpec) -> Vec<&str> {
    match cost {
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::SacrificePermanentWithManaValue { predicate, .. }
            | Extension::SacrificePermanentOrPay { predicate, .. }
            | Extension::SacrificePermanentOrPayMana { predicate, .. }
            | Extension::SacrificeAnotherPermanent(predicate)
            | Extension::SacrificePermanents { predicate, .. }
            | Extension::SacrificeAnyNumber(predicate)
            | Extension::ReturnPermanentsToHand { predicate, .. }
            | Extension::TapPermanentCount { predicate, .. }
            | Extension::UntapPermanentCount { predicate, .. },
        )
        | AdditionalCostSpec::Exile(predicate)
        | AdditionalCostSpec::Exhaust(predicate) => predicate.supertypes(),
        AdditionalCostSpec::Extension(
            Extension::CraftMaterials(_)
            | Extension::ExileCardsFromSingleGraveyard { .. }
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::Behold { .. }
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_),
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}

pub(super) fn keywords(cost: &AdditionalCostSpec) -> Vec<GrantedKeyword> {
    match cost {
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::SacrificePermanentWithManaValue { predicate, .. }
            | Extension::SacrificePermanentOrPay { predicate, .. }
            | Extension::SacrificePermanentOrPayMana { predicate, .. }
            | Extension::SacrificeAnotherPermanent(predicate)
            | Extension::SacrificePermanents { predicate, .. }
            | Extension::SacrificeAnyNumber(predicate)
            | Extension::ReturnPermanentsToHand { predicate, .. }
            | Extension::TapPermanentCount { predicate, .. }
            | Extension::UntapPermanentCount { predicate, .. },
        )
        | AdditionalCostSpec::Exile(predicate)
        | AdditionalCostSpec::Exhaust(predicate) => predicate.keywords(),
        AdditionalCostSpec::Extension(
            Extension::ExileCardsFromSingleGraveyard { .. }
            | Extension::CollectEvidence(_)
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::Behold { .. }
            | Extension::CraftMaterials(_)
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_)
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. },
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}
