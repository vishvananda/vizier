use super::{AdditionalCostDefinition, StackChoices, evaluate_number};

pub(in crate::game) fn additional_cost_object_choice_count(
    costs: &[AdditionalCostDefinition],
    choices: &StackChoices,
    static_count: usize,
) -> Option<usize> {
    if super::chosen_discard::is_group(costs) {
        return Some(costs.len());
    }
    if super::composite::is_composite(costs) {
        return super::composite::count(costs);
    }
    match costs {
        [AdditionalCostDefinition::CollectEvidence(_)] => {
            choices.ordered_objects.len().checked_sub(static_count)
        }
        [AdditionalCostDefinition::RemoveCounters { .. }] => {
            usize::try_from(choices.variables.get(&crate::state::VariableId(0))?.get()).ok()
        }
        [
            AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::DiscardXCards(_),
        ] => {
            let x = choices.variables.get(&crate::state::VariableId(0))?.get();
            u16::try_from(x).ok().map(usize::from)
        }
        [
            AdditionalCostDefinition::Behold {
                or_pay,
                grants_flash,
                ..
            },
        ] => Some(if or_pay.is_some() || *grants_flash {
            choices
                .ordered_objects
                .len()
                .saturating_sub(static_count)
                .min(1)
        } else {
            1
        }),
        [
            AdditionalCostDefinition::SacrificePermanentOrPay { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
            | AdditionalCostDefinition::Alternatives {
                otherwise: Some(_), ..
            },
        ] => Some(
            choices
                .ordered_objects
                .len()
                .saturating_sub(static_count)
                .min(1),
        ),
        [AdditionalCostDefinition::CraftMaterials(recipe)] => Some(if recipe.repeat_last {
            recipe.materials.len().max(choices.ordered_objects.len())
        } else {
            recipe.materials.len()
        }),
        []
        | [
            AdditionalCostDefinition::Flash(_)
            | AdditionalCostDefinition::Waterbend(_)
            | AdditionalCostDefinition::ForecastReveal { .. }
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::PutSourceCounters { .. }
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
            | AdditionalCostDefinition::DiscardHand
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::SacrificeGrantingObject
            | AdditionalCostDefinition::UnattachGrantingObject
            | AdditionalCostDefinition::TapGrantingObject
            | AdditionalCostDefinition::ExileGrantingObject
            // The rules name the cards; the payer chooses none.
            | AdditionalCostDefinition::MoveLibraryTop { .. }
            | AdditionalCostDefinition::SacrificeAnyNumber(_)
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::RemoveSourceCounters { .. }
            // The payment names these counters apart from its objects.
            | AdditionalCostDefinition::RemoveAnyCounters { .. }
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::PayPlayerCounters { .. }
            | AdditionalCostDefinition::PayLife(_)
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { source: true, .. },
        ] => Some(0),
        [AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { count, .. }] => {
            Some(usize::from(*count))
        }
        [AdditionalCostDefinition::SacrificePermanents { count, .. }] => Some(usize::from(*count)),
        [AdditionalCostDefinition::ReturnPermanentsToHand { count, .. }] => {
            usize::try_from(evaluate_number(count, choices)?).ok()
        }
        [
            AdditionalCostDefinition::ReturnUnblockedAttacker
            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
            | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
            | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
            | AdditionalCostDefinition::SacrificeAttachedCreature
            | AdditionalCostDefinition::SacrificePermanent(_)
            | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
            | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
            | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
            | AdditionalCostDefinition::ExileCardFromHand { .. }
            | AdditionalCostDefinition::ExilePermanent(_)
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
            | AdditionalCostDefinition::SacrificeTokenSubtype(_)
            | AdditionalCostDefinition::Blight(_)
            | AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::PutHandCardOnLibraryTop
            | AdditionalCostDefinition::Alternatives {
                otherwise: None, ..
            }
            | AdditionalCostDefinition::TapPermanent(_)
            | AdditionalCostDefinition::DiscardCard { .. },
        ] => Some(1),
        [
            AdditionalCostDefinition::ExileCardsFromYourGraveyard { count, .. }
            | AdditionalCostDefinition::DiscardPermanentsOfType { count, .. }
            | AdditionalCostDefinition::DiscardMatching { count, .. }
            | AdditionalCostDefinition::RevealCardsFromHand { count, .. }
            | AdditionalCostDefinition::RemoveCountersExact { count, .. }
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, .. }
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, .. },
        ] => (*count > 0).then_some(usize::from(*count)),
        [
            AdditionalCostDefinition::TapPermanentCount { count, .. }
            | AdditionalCostDefinition::UntapPermanentCount { count, .. },
        ] => Some(usize::from(*count)).filter(|count| *count > 0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn top_colored_graveyard_cost_uses_the_full_printed_count() {
        for count in [0, 1, 3, u16::MAX] {
            let cost = [
                AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                    count,
                    color: vizier_content_magic::ManaColor::Black,
                    exclude_source: true,
                },
            ];
            assert_eq!(
                additional_cost_object_choice_count(&cost, &StackChoices::default(), 2),
                Some(usize::from(count))
            );
        }
    }

    #[test]
    fn exile_x_cost_count_uses_only_the_announced_nonnegative_x() {
        crate::game::resolution_object_choice::tests::sacrificed_activation_object_preserves_search_and_decline_across_checkpoints();
        crate::game::additional_cost::sacrifice_or_pay::tests::sacrifice_or_pay_offers_only_legal_permanents_and_selects_the_matching_payment();
        let cost = [AdditionalCostDefinition::ExileXCardsFromYourGraveyard];
        let mut choices = StackChoices::default();
        assert_eq!(
            additional_cost_object_choice_count(&cost, &choices, 0),
            None
        );
        for (x, expected) in [
            (0, Some(0)),
            (2, Some(2)),
            (1, Some(1)),
            (-1, None),
            (65536, None),
        ] {
            choices
                .variables
                .insert(crate::state::VariableId(0), x.into());
            assert_eq!(
                additional_cost_object_choice_count(&cost, &choices, 0),
                expected
            );
        }
    }
}
