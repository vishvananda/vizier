//! Registry references from common costs and Magic compound cost leaves.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::ability_spec::PermanentAlternativeSpec as PermanentAlternative;
use crate::{
    AdditionalCostExtension as Extension, AdditionalCostSpec, GrantedKeyword, PermanentType,
};
use vizier_content_magic::BeholdQuality;
fn alternative_predicate(
    permanent: Option<&PermanentAlternative>,
) -> Option<&crate::TargetSpecPredicate> {
    match permanent {
        Some(PermanentAlternative::Sacrifice(predicate) | PermanentAlternative::Tap(predicate)) => {
            Some(predicate)
        }
        Some(PermanentAlternative::Blight(_)) | None => None,
    }
}

pub(super) fn permanent_types(cost: &AdditionalCostSpec) -> Vec<PermanentType> {
    match cost {
        AdditionalCostSpec::Extension(Extension::Counted { each, .. }) => permanent_types(each),
        AdditionalCostSpec::Extension(Extension::Alternatives { permanent, .. }) => {
            alternative_predicate(permanent.as_ref())
                .map(crate::TargetSpecPredicate::permanent_types)
                .unwrap_or_default()
        }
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
            Extension::RemoveCountersExact { predicate, .. }
            | Extension::RemoveAnyCounters { predicate, .. }
            | Extension::SacrificePermanentWithManaValue { predicate, .. }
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
            | Extension::BlightX
            | Extension::SacrificeAttachedCreature
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::Behold {
                quality: BeholdQuality::Creature | BeholdQuality::CreatureOrWarped,
                ..
            },
        ) => {
            vec![crate::PermanentType::Creature]
        }
        AdditionalCostSpec::Extension(Extension::DiscardPermanentsOfType {
            permanent_type,
            ..
        }) => vec![*permanent_type],
        AdditionalCostSpec::Extension(Extension::DiscardXCards(permanent_type)) => {
            permanent_type.iter().copied().collect()
        }
        AdditionalCostSpec::Extension(
            Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::DiscardHand
            | Extension::EachOtherPlayerGainsLife(_)
            | Extension::MoveLibraryTop { .. }
            | Extension::PayPlayerCounters { .. }
            | Extension::Behold {
                quality: BeholdQuality::Subtype(_),
                ..
            }
            | Extension::SacrificeTokenSubtype(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::ExileTopTypedCardOfYourGraveyard(_)
            | Extension::ExileTopColoredCardsFromYourGraveyard { .. }
            | Extension::GraveyardCardsToLibraryBottom { .. }
            | Extension::SacrificeGrantingObject
            | Extension::UnattachGrantingObject
            | Extension::TapGrantingObject
            | Extension::ExileGrantingObject
            | Extension::PutOpponentExiledCardIntoGraveyard
            | Extension::PutExiledWithSourceIntoGraveyard { .. }
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::PutHandCardOnLibraryTop
            | Extension::DiscardCard { .. }
            | Extension::ExileCardFromHand { .. }
            | Extension::RevealCardsFromHand { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_)
            | Extension::DiscardMatching { .. },
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}

pub(super) fn token_subtype(cost: &AdditionalCostSpec) -> Option<&str> {
    match cost {
        AdditionalCostSpec::Extension(Extension::Counted { each, .. }) => token_subtype(each),
        AdditionalCostSpec::Extension(
            Extension::Behold {
                quality: BeholdQuality::Subtype(subtype),
                ..
            }
            | Extension::SacrificeTokenSubtype(subtype),
        ) => Some(subtype.as_str()),
        AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::RemoveCounters { .. }
        | AdditionalCostSpec::Sacrifice(_)
        | AdditionalCostSpec::Extension(
            Extension::Behold {
                quality: BeholdQuality::Creature | BeholdQuality::CreatureOrWarped,
                ..
            }
            | Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::DiscardHand
            | Extension::EachOtherPlayerGainsLife(_)
            | Extension::PayPlayerCounters { .. }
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
            | Extension::ExileTopTypedCardOfYourGraveyard(_)
            | Extension::ExileTopColoredCardsFromYourGraveyard { .. }
            | Extension::GraveyardCardsToLibraryBottom { .. }
            | Extension::SacrificeGrantingObject
            | Extension::UnattachGrantingObject
            | Extension::TapGrantingObject
            | Extension::ExileGrantingObject
            | Extension::PutOpponentExiledCardIntoGraveyard
            | Extension::PutExiledWithSourceIntoGraveyard { .. }
            | Extension::TapPermanentCount { .. }
            | Extension::UntapPermanentCount { .. }
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::BlightX
            | Extension::DiscardXCards(_)
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::PutHandCardOnLibraryTop
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::ExileCardFromHand { .. }
            | Extension::RevealCardsFromHand { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_)
            | Extension::Alternatives { .. }
            | Extension::DiscardMatching { .. }
            | Extension::RemoveCountersExact { .. }
            | Extension::RemoveAnyCounters { .. }
            | Extension::MoveLibraryTop { .. },
        )
        | AdditionalCostSpec::Exile(_)
        | AdditionalCostSpec::Exhaust(_)
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => None,
    }
}

pub(super) fn subtypes(cost: &AdditionalCostSpec) -> Vec<&str> {
    match cost {
        AdditionalCostSpec::Extension(Extension::Counted { each, .. }) => subtypes(each),
        AdditionalCostSpec::Extension(Extension::Alternatives {
            permanent, discard, ..
        }) => alternative_predicate(permanent.as_ref())
            .into_iter()
            .flat_map(|predicate| predicate.subtypes())
            .chain(
                discard
                    .iter()
                    .filter_map(|discard| discard.object.as_ref())
                    .flat_map(crate::ability_spec::SelectionPredicateSpec::subtypes),
            )
            .collect(),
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
        AdditionalCostSpec::Extension(Extension::DiscardMatching { object, .. }) => {
            object.subtypes().collect()
        }
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::RemoveCountersExact { predicate, .. }
            | Extension::RemoveAnyCounters { predicate, .. }
            | Extension::SacrificePermanentWithManaValue { predicate, .. }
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
            | Extension::ExileTopTypedCardOfYourGraveyard(_)
            | Extension::ExileTopColoredCardsFromYourGraveyard { .. }
            | Extension::GraveyardCardsToLibraryBottom { .. }
            | Extension::SacrificeGrantingObject
            | Extension::UnattachGrantingObject
            | Extension::TapGrantingObject
            | Extension::ExileGrantingObject
            | Extension::PutOpponentExiledCardIntoGraveyard
            | Extension::PutExiledWithSourceIntoGraveyard { .. }
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::PutHandCardOnLibraryTop
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::ExileCardFromHand { .. }
            | Extension::RevealCardsFromHand { .. }
            | Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::DiscardHand
            | Extension::EachOtherPlayerGainsLife(_)
            | Extension::MoveLibraryTop { .. }
            | Extension::PayPlayerCounters { .. }
            | Extension::Behold { .. }
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::BlightX
            | Extension::DiscardXCards(_)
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
        AdditionalCostSpec::Extension(Extension::Counted { each, .. }) => supertypes(each),
        AdditionalCostSpec::Extension(Extension::Alternatives { permanent, .. }) => {
            alternative_predicate(permanent.as_ref())
                .map(|predicate| predicate.supertypes())
                .unwrap_or_default()
        }
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::RemoveCountersExact { predicate, .. }
            | Extension::RemoveAnyCounters { predicate, .. }
            | Extension::SacrificePermanentWithManaValue { predicate, .. }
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
            | Extension::PutHandCardOnLibraryTop
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::ExileCardFromHand { .. }
            | Extension::RevealCardsFromHand { .. }
            | Extension::CollectEvidence(_)
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::DiscardHand
            | Extension::EachOtherPlayerGainsLife(_)
            | Extension::MoveLibraryTop { .. }
            | Extension::PayPlayerCounters { .. }
            | Extension::Behold { .. }
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::BlightX
            | Extension::DiscardXCards(_)
            | Extension::ExileTopCardOfYourGraveyard
            | Extension::ExileTopTypedCardOfYourGraveyard(_)
            | Extension::ExileTopColoredCardsFromYourGraveyard { .. }
            | Extension::GraveyardCardsToLibraryBottom { .. }
            | Extension::SacrificeGrantingObject
            | Extension::UnattachGrantingObject
            | Extension::TapGrantingObject
            | Extension::ExileGrantingObject
            | Extension::PutOpponentExiledCardIntoGraveyard
            | Extension::PutExiledWithSourceIntoGraveyard { .. }
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_)
            | Extension::DiscardMatching { .. },
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}

pub(super) fn keywords(cost: &AdditionalCostSpec) -> Vec<GrantedKeyword> {
    match cost {
        AdditionalCostSpec::Extension(Extension::Counted { each, .. }) => keywords(each),
        AdditionalCostSpec::Extension(Extension::Alternatives { permanent, .. }) => {
            alternative_predicate(permanent.as_ref())
                .map(crate::TargetSpecPredicate::keywords)
                .unwrap_or_default()
        }
        AdditionalCostSpec::RemoveCounters {
            selection: predicate,
            ..
        }
        | AdditionalCostSpec::Sacrifice(predicate)
        | AdditionalCostSpec::Extension(
            Extension::RemoveCountersExact { predicate, .. }
            | Extension::RemoveAnyCounters { predicate, .. }
            | Extension::SacrificePermanentWithManaValue { predicate, .. }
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
            | Extension::ExileTopTypedCardOfYourGraveyard(_)
            | Extension::ExileTopColoredCardsFromYourGraveyard { .. }
            | Extension::GraveyardCardsToLibraryBottom { .. }
            | Extension::SacrificeGrantingObject
            | Extension::UnattachGrantingObject
            | Extension::TapGrantingObject
            | Extension::ExileGrantingObject
            | Extension::PutOpponentExiledCardIntoGraveyard
            | Extension::PutExiledWithSourceIntoGraveyard { .. }
            | Extension::Flash(_)
            | Extension::Waterbend(_)
            | Extension::DiscardHand
            | Extension::EachOtherPlayerGainsLife(_)
            | Extension::MoveLibraryTop { .. }
            | Extension::PayPlayerCounters { .. }
            | Extension::Behold { .. }
            | Extension::CraftMaterials(_)
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature
            | Extension::Blight(_)
            | Extension::ExileCardsFromYourGraveyard { .. }
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::BlightX
            | Extension::DiscardXCards(_)
            | Extension::ExertSource
            | Extension::TapAttachedPermanent
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::ForecastReveal { .. }
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::DiscardChosenCard
            | Extension::PutHandCardOnLibraryTop
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::DiscardRandomCards(_)
            | Extension::DiscardMatching { .. }
            | Extension::DiscardPermanentsOfType { .. }
            | Extension::DiscardCard { .. }
            | Extension::ExileCardFromHand { .. }
            | Extension::RevealCardsFromHand { .. },
        )
        | AdditionalCostSpec::PutSourceCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. }
        | AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::PayLife(_) => Vec::new(),
    }
}
