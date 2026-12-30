//! Presentation of the next typed object cost. Offer IDs and payment semantics
//! remain owned by the additional-cost selector and its current prefix.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::AdditionalCostDefinition;

use crate::game::additional_cost::additional_cost_object_choice_count;
use crate::state::StackChoices;

pub(super) fn object_cost_label(
    costs: Option<&[AdditionalCostDefinition]>,
    choices: &StackChoices,
    static_count: usize,
    open: Option<&AdditionalCostDefinition>,
) -> &'static str {
    let Some(costs) = costs else {
        // Static sacrifice taxes need not have a printed ability.
        return "Sacrifice";
    };
    if matches!(
        costs,
        [AdditionalCostDefinition::Behold {
            hand_only: false,
            ..
        }]
    ) && choices.ordered_objects.is_empty()
    {
        return if static_count == 0 {
            "Behold"
        } else {
            "Behold or sacrifice"
        };
    }
    let Some(count) = additional_cost_object_choice_count(costs, choices, static_count) else {
        // The selector currently admits only supported cost shapes. A neutral
        // presentation must never invent a different operation for future data.
        return "Choose for cost";
    };
    // A list of several components is labelled by the component that the
    // next choice pays.
    let Some(cost) = open.or_else(|| costs.first()) else {
        return "Sacrifice";
    };
    // Variable-size costs use their own stopping condition rather than the
    // fixed printed count. Otherwise remaining offers belong to static taxes.
    if !matches!(
        cost,
        AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::CraftMaterials(_)
            | AdditionalCostDefinition::SacrificeAnyNumber(_)
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
            | AdditionalCostDefinition::Alternatives { .. }
    ) && choices.ordered_objects.len() >= count
    {
        return "Sacrifice";
    }
    match cost {
        // The assembled list holds each counted part by its counted form.
        AdditionalCostDefinition::CollectEvidence(_) => "Collect evidence",
        AdditionalCostDefinition::PutSourceCounters { .. } => "Put counters",
        AdditionalCostDefinition::Flash(_) => "Pay for flash",
        AdditionalCostDefinition::Waterbend(_) => "Waterbend",
        AdditionalCostDefinition::ForecastReveal { .. }
        | AdditionalCostDefinition::RevealCardsFromHand { .. }
        | AdditionalCostDefinition::Behold {
            hand_only: true, ..
        } => "Reveal",
        AdditionalCostDefinition::Behold { .. } => "Behold",
        AdditionalCostDefinition::Counted { .. }
        | AdditionalCostDefinition::Alternatives { .. } => "Choose for cost",
        AdditionalCostDefinition::SacrificePermanentOrPay { .. }
        | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. } => "Sacrifice or pay",
        AdditionalCostDefinition::SacrificePermanent(_)
        | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
        | AdditionalCostDefinition::SacrificeAttachedCreature
        | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
        | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
        | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
        | AdditionalCostDefinition::SacrificePermanents { .. }
        | AdditionalCostDefinition::SacrificeAnyNumber(_)
        | AdditionalCostDefinition::SacrificeTokenSubtype(_)
        | AdditionalCostDefinition::SacrificeGrantingObject => "Sacrifice",
        AdditionalCostDefinition::UnattachGrantingObject => "Unattach",
        AdditionalCostDefinition::ExileGrantingObject
        | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
        | AdditionalCostDefinition::CraftMaterials(_)
        | AdditionalCostDefinition::ExilePermanent(_)
        | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
        | AdditionalCostDefinition::ExileCardFromHand { .. }
        | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
        | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
        | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
        | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. } => "Exile",
        AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
        | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. } => "Put into graveyard",
        AdditionalCostDefinition::PutHandCardOnLibraryTop
        | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. } => "Put on library",
        AdditionalCostDefinition::ReturnUnblockedAttacker
        | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
        | AdditionalCostDefinition::ReturnPermanentsToHand { .. } => "Return to hand",
        AdditionalCostDefinition::DiscardPermanentsOfType { .. }
        | AdditionalCostDefinition::DiscardChosenCard
        | AdditionalCostDefinition::BlightX
        | AdditionalCostDefinition::DiscardXCards(_)
        | AdditionalCostDefinition::DiscardCard { .. }
        | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
        | AdditionalCostDefinition::DiscardRandomCards(_)
        | AdditionalCostDefinition::DiscardMatching { .. } => "Discard",
        AdditionalCostDefinition::TapGrantingObject
        | AdditionalCostDefinition::TapPermanent(_)
        | AdditionalCostDefinition::TapPermanentCount { .. }
        | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
        | AdditionalCostDefinition::TapAttachedPermanent => "Tap",
        AdditionalCostDefinition::ExertSource => "Exert",
        AdditionalCostDefinition::UntapPermanentCount { .. } => "Untap",
        AdditionalCostDefinition::GainLife { .. }
        | AdditionalCostDefinition::EachOtherPlayerGainsLife(_) => "Grant life",
        AdditionalCostDefinition::PayLife(_) => "Pay life",
        AdditionalCostDefinition::DiscardHand => "Discard hand",
        AdditionalCostDefinition::MoveLibraryTop {
            destination: vizier_content_magic::LibraryTopDestination::Exile,
            ..
        } => "Exile from library",
        AdditionalCostDefinition::MoveLibraryTop {
            destination: vizier_content_magic::LibraryTopDestination::Graveyard,
            ..
        } => "Mill",
        AdditionalCostDefinition::PayPlayerCounters { .. } => "Pay energy",
        AdditionalCostDefinition::Blight(_) => "Blight",
        AdditionalCostDefinition::RemoveSourceCounters { .. }
        | AdditionalCostDefinition::RemoveCounters { .. }
        | AdditionalCostDefinition::RemoveCountersExact { .. }
        | AdditionalCostDefinition::RemoveAnyCounters { .. } => "Remove counter",
    }
}

/// The label of one offer of a counter of any kind.
pub(super) fn counter_label(kind: crate::state::CounterKindId) -> String {
    format!(
        "Remove one {} counter",
        crate::game::value_choice::counter_name(kind)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ObjectReference;
    use vizier_core::ObjectId;

    #[test]
    fn printed_choices_keep_their_verb_until_static_sacrifice_taxes_remain() {
        let craft = [AdditionalCostDefinition::CraftMaterials(
            vizier_content_magic::craft::CraftRecipe {
                materials: vec![vizier_content_magic::craft::CraftMaterial::Any],
                repeat_last: true,
                distinct_creature_types: false,
            },
        )];
        let mut material_choices = StackChoices::default();
        assert_eq!(
            object_cost_label(Some(&craft), &material_choices, 0, None),
            "Exile"
        );
        material_choices
            .ordered_objects
            .push(ObjectReference::Live(ObjectId::from_parts(3, 1)));
        assert_eq!(
            object_cost_label(Some(&craft), &material_choices, 0, None),
            "Exile"
        );
        let costs = [AdditionalCostDefinition::ExileCardsFromSingleGraveyard {
            count: 2,
            card_types: Vec::new(),
        }];
        let mut choices = StackChoices::default();
        assert_eq!(object_cost_label(Some(&costs), &choices, 0, None), "Exile");
        choices
            .ordered_objects
            .push(ObjectReference::Live(ObjectId::from_parts(1, 1)));
        assert_eq!(object_cost_label(Some(&costs), &choices, 0, None), "Exile");
        choices
            .ordered_objects
            .push(ObjectReference::Live(ObjectId::from_parts(2, 1)));
        assert_eq!(
            object_cost_label(Some(&costs), &choices, 0, None),
            "Sacrifice"
        );
        assert_eq!(object_cost_label(None, &choices, 0, None), "Sacrifice");
    }

    #[test]
    fn top_colored_graveyard_cards_are_labeled_exile_until_tax_choices() {
        let costs = [
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count: 3,
                color: vizier_content_magic::ManaColor::Black,
                exclude_source: false,
            },
        ];
        let mut choices = StackChoices::default();
        for index in 0..3 {
            assert_eq!(object_cost_label(Some(&costs), &choices, 0, None), "Exile");
            choices
                .ordered_objects
                .push(ObjectReference::Live(ObjectId::from_parts(index, 1)));
        }
        assert_eq!(
            object_cost_label(Some(&costs), &choices, 0, None),
            "Sacrifice"
        );
    }

    #[test]
    fn crew_does_not_become_a_sacrifice_after_selecting_a_creature() {
        let costs = [AdditionalCostDefinition::TapCreaturesTotalPower {
            minimum_power: 4,
            exclude_source: false,
        }];
        let mut choices = StackChoices::default();
        assert_eq!(object_cost_label(Some(&costs), &choices, 0, None), "Tap");
        choices
            .ordered_objects
            .push(ObjectReference::Live(ObjectId::from_parts(1, 1)));
        assert_eq!(object_cost_label(Some(&costs), &choices, 0, None), "Tap");
    }
}
