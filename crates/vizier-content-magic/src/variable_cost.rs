//! Variable announcement requirements of every typed additional cost.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{AdditionalCostDefinition as Cost, NumberExpr};

/// Whether a player announces a number as this cost is paid (rule 107.3a).
#[must_use]
pub fn cost_announces_number(cost: &Cost) -> bool {
    match cost {
        Cost::Counted { .. }
        | Cost::RemoveCounters { .. }
        | Cost::DiscardXCards(_)
        | Cost::BlightX
        | Cost::ExileXCardsFromYourGraveyard => true,
        Cost::GainLife { amount: value, .. } | Cost::PayLife(value) => number_uses_chosen_x(value),
        Cost::RemoveSourceCounters { count, .. } | Cost::ReturnPermanentsToHand { count, .. } => {
            number_uses_chosen_x(count)
        }
        Cost::DiscardMatching { object, .. } => object
            .inputs
            .contains(&crate::TargetPredicateInput::ChosenX),
        Cost::SacrificePermanentWithManaValue { mana_value, .. } => {
            number_uses_chosen_x(mana_value)
        }
        Cost::SacrificePermanentOrPay { .. }
        | Cost::SacrificePermanentOrPayMana { .. }
        | Cost::CollectEvidence(_)
        | Cost::Flash(_)
        | Cost::Waterbend(_)
        | Cost::EachOtherPlayerGainsLife(_)
        | Cost::DiscardHand
        | Cost::MoveLibraryTop { .. }
        | Cost::PayPlayerCounters { .. }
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
        | Cost::PutHandCardOnLibraryTop
        | Cost::DiscardPermanentsOfType { .. }
        | Cost::SacrificeTokenSubtype(_)
        | Cost::TapAttachedPermanent
        | Cost::ExertSource
        | Cost::ExileCardsFromYourGraveyard { .. }
        | Cost::ExileCardsFromSingleGraveyard { .. }
        | Cost::ExileTopCardOfYourGraveyard
        | Cost::ExileTopTypedCardOfYourGraveyard(_)
        | Cost::ExileTopColoredCardsFromYourGraveyard { .. }
        | Cost::GraveyardCardsToLibraryBottom { .. }
        | Cost::PutOpponentExiledCardIntoGraveyard
        | Cost::PutExiledWithSourceIntoGraveyard { .. }
        | Cost::RevealCardsFromHand { .. }
        | Cost::SacrificeGrantingObject
        | Cost::UnattachGrantingObject
        | Cost::TapGrantingObject
        | Cost::ExileGrantingObject
        | Cost::TapPermanent(_)
        | Cost::TapPermanentCount { .. }
        | Cost::UntapPermanentCount { .. }
        | Cost::TapCreaturesTotalPower { .. }
        | Cost::DiscardLastCardDrawnThisTurn
        | Cost::Alternatives { .. }
        | Cost::RemoveCountersExact { .. }
        | Cost::RemoveAnyCounters { .. }
        | Cost::DiscardRandomCards(_)
        | Cost::PutSourceCounters { .. }
        | Cost::DiscardCard { .. } => false,
    }
}

fn number_uses_chosen_x(value: &NumberExpr) -> bool {
    match value {
        NumberExpr::Variable(crate::NumberVariable::ChosenX) => true,
        NumberExpr::Add(left, right) | NumberExpr::Subtract(left, right) => {
            number_uses_chosen_x(left) || number_uses_chosen_x(right)
        }
        NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControllerHandCardCount
            | crate::NumberQuery::ControllerCommanderColorCount
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Constant(_)
        | NumberExpr::Variable(
            crate::NumberVariable::Star
            | crate::NumberVariable::TargetManaValue
            | crate::NumberVariable::ControllerSpeed,
        ) => false,
    }
}
