//! Which components one payment can fill together (CR 601.2h). A cost list is
//! paid part by part: each component takes a resource of its own or a fixed
//! number of objects, and every chosen object fills one slot.
use super::{AbilityZone, AdditionalCostDefinition, NumberExpr, TargetPredicate};

/// The most objects that one cost list takes. It bounds the completion search.
pub const MAXIMUM_COST_LIST_OBJECTS: usize = 32;

/// What one component of a list takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostListPart {
    Life,
    Energy,
    RandomDiscard,
    Exert,
    SourceCounterPlacement,
    SourceReveal,
    /// Cards from the top of the payer's library.
    LibraryTop,
    /// Paid with the mana of the cost.
    Mana,
    /// Counters of any kind that the payer names (rule 122.1). They leave
    /// permanents before an object of the list moves (rule 601.2h).
    Counters,
    /// This many objects, one slot each.
    Objects {
        count: usize,
        act: CostListAct,
    },
}

/// Where a chosen object is, and whether paying moves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostListAct {
    /// A permanent that leaves the battlefield.
    Depart,
    /// A permanent that stays: it is tapped or gets counters.
    Stay,
    /// A card that leaves the payer's hand.
    Hand,
    /// A card that leaves the payer's graveyard.
    Graveyard,
}

/// `None` for a component that only a single-cost owner pays: its number of
/// objects is a choice, or the owner keeps a choice of its own.
#[must_use]
pub fn cost_list_part(cost: &AdditionalCostDefinition) -> Option<CostListPart> {
    use AdditionalCostDefinition as Cost;
    let objects = |count: usize, act| Some(CostListPart::Objects { count, act });
    match cost {
        // The smallest list that the announced number can give.
        Cost::Counted { each, .. } => cost_list_part(each),
        Cost::PayLife(_) => Some(CostListPart::Life),
        Cost::PayPlayerCounters { .. } => Some(CostListPart::Energy),
        Cost::DiscardRandomCards(_) => Some(CostListPart::RandomDiscard),
        Cost::ExertSource => Some(CostListPart::Exert),
        Cost::PutSourceCounters { .. } => Some(CostListPart::SourceCounterPlacement),
        Cost::ForecastReveal { .. } => Some(CostListPart::SourceReveal),
        Cost::MoveLibraryTop { .. } => Some(CostListPart::LibraryTop),
        Cost::Flash(_) | Cost::Waterbend(_) => Some(CostListPart::Mana),
        Cost::SacrificePermanent(_)
        | Cost::SacrificeAnotherPermanent(_)
        | Cost::SacrificeTokenSubtype(_)
        | Cost::SacrificeAttachedCreature
        // Two casualties of one spell are two parts (rule 702.153b).
        | Cost::SacrificeCreaturePowerAtLeast(_) => objects(1, CostListAct::Depart),
        Cost::SacrificePermanents { count, .. } => {
            objects(usize::from(*count), CostListAct::Depart)
        }
        Cost::ReturnPermanentsToHand { count, .. } => {
            let NumberExpr::Constant(count) = count else {
                return None;
            };
            objects(usize::try_from(*count).ok()?, CostListAct::Depart)
        }
        Cost::ExilePermanent(predicate) => {
            let act = if matches!(
                predicate,
                TargetPredicate::SourceControllerZoneCards {
                    zone: AbilityZone::Graveyard,
                    ..
                } | TargetPredicate::ZoneCards {
                    zone: AbilityZone::Graveyard,
                    ..
                }
            ) {
                CostListAct::Graveyard
            } else {
                CostListAct::Depart
            };
            objects(1, act)
        }
        Cost::TapPermanent(_) | Cost::Blight(_) => objects(1, CostListAct::Stay),
        Cost::TapPermanentCount { count, .. } => objects(usize::from(*count), CostListAct::Stay),
        Cost::DiscardChosenCard | Cost::DiscardCard { .. } => objects(1, CostListAct::Hand),
        Cost::ExileCardFromHand { count, .. } => objects(usize::from(*count), CostListAct::Hand),
        Cost::DiscardPermanentsOfType { count, .. } | Cost::DiscardMatching { count, .. } => {
            objects(usize::from(*count), CostListAct::Hand)
        }
        Cost::ExileCardsFromYourGraveyard { count, .. }
        | Cost::ExileTopColoredCardsFromYourGraveyard { count, .. } => {
            objects(usize::from(*count), CostListAct::Graveyard)
        }
        Cost::ExileTopCardOfYourGraveyard | Cost::ExileTopTypedCardOfYourGraveyard(_) => {
            objects(1, CostListAct::Graveyard)
        }
        // The source pays without a choice, so no list holds it beside
        // another part.
        Cost::GraveyardCardsToLibraryBottom { count, source } => (!*source)
            .then(|| objects(usize::from(*count), CostListAct::Graveyard))
            .flatten(),
        Cost::RemoveAnyCounters { .. } => Some(CostListPart::Counters),
        // A list reads its pools from the payer's zones; exile is shared.
        Cost::PutOpponentExiledCardIntoGraveyard
        | Cost::PutExiledWithSourceIntoGraveyard { .. }
        | Cost::RevealCardsFromHand { .. }
        | Cost::SacrificeGrantingObject
        | Cost::UnattachGrantingObject
        | Cost::TapGrantingObject
        | Cost::ExileGrantingObject
        | Cost::CollectEvidence(_)
        // Payment replaces it with the number of counters.
        | Cost::BlightX
        | Cost::RemoveCounters { .. }
        | Cost::RemoveSourceCounters { .. }
        | Cost::Behold { .. }
        | Cost::CraftMaterials(_)
        | Cost::RevealSourceReturnUnblockedAttacker
        | Cost::ReturnUnblockedAttacker
        | Cost::SacrificeArtifactEnchantmentOrToken
        | Cost::SacrificePermanentWithManaValue { .. }
        | Cost::SacrificePermanentOrPayMana { .. }
        | Cost::SacrificePermanentOrPay { .. }
        | Cost::SacrificeAnyNumber(_)
        | Cost::DiscardHand
        | Cost::EachOtherPlayerGainsLife(_)
        | Cost::Alternatives { .. }
        | Cost::RemoveCountersExact { .. }
        | Cost::TapAttachedPermanent
        | Cost::ExileXCardsFromYourGraveyard
        | Cost::DiscardXCards(_)
        | Cost::ExileCardsFromSingleGraveyard { .. }
        | Cost::UntapPermanentCount { .. }
        | Cost::TapCreaturesTotalPower { .. }
        | Cost::DiscardLastCardDrawnThisTurn
        // The part pays only as a whole cost: its card stays hidden.
        | Cost::PutHandCardOnLibraryTop
        | Cost::GainLife { .. } => None,
    }
}

/// Whether one payment fills the whole list.
#[must_use]
pub fn cost_list_payable(costs: &[AdditionalCostDefinition]) -> bool {
    costs
        .iter()
        .map(cost_list_part)
        .collect::<Option<Vec<_>>>()
        .is_some_and(|parts| cost_list_parts_payable(&parts))
}

/// The one rule for a list: each resource once, no object that the player both
/// keeps in place and moves, no card at random beside a chosen card, and a
/// bounded number of objects.
#[must_use]
pub fn cost_list_parts_payable(parts: &[CostListPart]) -> bool {
    let takes = |wanted: CostListAct| {
        parts
            .iter()
            .filter(|part| matches!(part, CostListPart::Objects { act, .. } if *act == wanted))
            .count()
    };
    let resource_twice = parts.iter().enumerate().any(|(index, part)| {
        !matches!(part, CostListPart::Objects { .. } | CostListPart::Mana)
            && parts[..index].contains(part)
    });
    let objects = parts.iter().try_fold(0usize, |total, part| match part {
        CostListPart::Objects { count: 0, .. } => None,
        CostListPart::Objects { count, .. } => total.checked_add(*count),
        CostListPart::Life
        | CostListPart::Energy
        | CostListPart::RandomDiscard
        | CostListPart::Exert
        | CostListPart::SourceCounterPlacement
        | CostListPart::SourceReveal
        | CostListPart::LibraryTop
        | CostListPart::Counters
        | CostListPart::Mana => Some(total),
    });
    !resource_twice
        && objects.is_some_and(|objects| objects <= MAXIMUM_COST_LIST_OBJECTS)
        && (takes(CostListAct::Stay) == 0
            || takes(CostListAct::Stay) == 1 && takes(CostListAct::Depart) == 0)
        && (takes(CostListAct::Hand) == 0 || !parts.contains(&CostListPart::RandomDiscard))
}

/// What the chosen objects of one activation cost must be together, as "two
/// cards that share a color". Each object also meets the cost by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CostObjectRelation {
    ShareName,
    ShareColor,
    ShareCreatureType,
    DifferentNames,
}
