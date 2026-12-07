//! Variable announcement requirements of every typed additional cost.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::AdditionalCostDefinition as Cost;

pub(super) fn has_variable(cost: &Cost) -> bool {
    match cost {
        Cost::RemoveCounters { .. } => true,
        Cost::GainLife { amount: value, .. } | Cost::PayLife(value) => {
            super::number_uses_chosen_x(value)
        }
        Cost::RemoveSourceCounters { count, .. } | Cost::ReturnPermanentsToHand { count, .. } => {
            super::number_uses_chosen_x(count)
        }
        Cost::SacrificePermanentWithManaValue { mana_value, .. } => {
            super::number_uses_chosen_x(mana_value)
        }
        Cost::SacrificePermanentOrPay { .. }
        | Cost::SacrificePermanentOrPayMana { .. }
        | Cost::CollectEvidence(_)
        | Cost::Flash(_)
        | Cost::Waterbend(_)
        | Cost::ForecastReveal { .. }
        | Cost::SacrificeCreaturePowerAtLeast(_)
        | Cost::SacrificeAttachedCreature
        | Cost::Behold { .. }
        | Cost::CraftMaterials(_)
        | Cost::RevealSourceReturnUnblockedAttacker
        | Cost::ReturnUnblockedAttacker
        | Cost::SacrificeArtifactEnchantmentOrToken
        | Cost::SacrificePermanent(_)
        | Cost::ExilePermanent(_)
        | Cost::ExileCardFromHand { .. }
        | Cost::SacrificeAnotherPermanent(_)
        | Cost::SacrificePermanents { .. }
        | Cost::SacrificeAnyNumber(_)
        | Cost::Blight(_)
        | Cost::DiscardChosenCard
        | Cost::DiscardPermanentsOfType { .. }
        | Cost::SacrificeTokenSubtype(_)
        | Cost::TapAttachedPermanent
        | Cost::ExertSource
        | Cost::ExileXCardsFromYourGraveyard
        | Cost::ExileCardsFromYourGraveyard { .. }
        | Cost::ExileCardsFromSingleGraveyard { .. }
        | Cost::ExileTopCardOfYourGraveyard
        | Cost::TapPermanent(_)
        | Cost::TapPermanentCount { .. }
        | Cost::UntapPermanentCount { .. }
        | Cost::TapCreaturesTotalPower { .. }
        | Cost::DiscardLastCardDrawnThisTurn
        | Cost::DiscardRandomCards(_)
        | Cost::PutSourceCounters { .. }
        | Cost::DiscardCard { .. } => false,
    }
}
