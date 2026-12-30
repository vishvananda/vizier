//! Candidates for a single printed additional cost after prefix validation.
use super::{
    AdditionalCostDefinition, MagicEngine, ObjectId, ObjectReference, PlayerId, StackChoices,
    TargetPredicate, ZoneKind, any_number, behold, crew, keyword_action_blight,
};

impl MagicEngine {
    pub(super) fn pending_printed_cost_candidates(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
        cost: &AdditionalCostDefinition,
    ) -> Vec<ObjectId> {
        match cost {
            AdditionalCostDefinition::CollectEvidence(_) => {
                super::evidence::candidates(self, player, choices)
            }
            cost @ (AdditionalCostDefinition::RemoveCounters { .. }
            | AdditionalCostDefinition::RemoveCountersExact { .. }) => {
                super::counter_removal::objects(self, player, cost, choices)
            }
            cost @ AdditionalCostDefinition::Alternatives { .. } => {
                super::sacrifice_or_pay::pending_objects(self, player, subject, cost, choices)
            }
            AdditionalCostDefinition::Behold { quality, .. } => {
                behold::candidates(self, player, subject, *quality)
            }
            AdditionalCostDefinition::ReturnUnblockedAttacker
            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker => self
                .objects_in(self.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .filter(|object| {
                    self.unblocked_attacker_cost_matches(player, subject, *object)
                        && !self.selected_mana_activation_disposes(*object)
                })
                .collect(),
            AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(power) => {
                super::super::casualty::pending_objects(self, player, subject, choices, *power)
            }
            AdditionalCostDefinition::SacrificeAttachedCreature => {
                super::attached_sacrifice::candidates(self, player, subject)
            }
            AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken => self
                .pending_sacrifice_objects(player, subject, choices)
                .into_iter()
                .filter(|object| super::super::bargain::matches(self, player, *object))
                .collect(),
            AdditionalCostDefinition::SacrificePermanent(predicate)
            | AdditionalCostDefinition::SacrificePermanentOrPay { predicate, .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, .. } => self
                .pending_sacrifice_objects(player, subject, choices)
                .into_iter()
                .filter(|object| {
                    self.sacrifice_cost_object_matches(player, subject, predicate, *object)
                })
                .collect(),
            cost @ AdditionalCostDefinition::SacrificePermanentWithManaValue { .. } => self
                .pending_sacrifice_objects(player, subject, choices)
                .into_iter()
                .filter(|object| {
                    self.additional_cost_object_matches(player, subject, cost, *object, choices)
                })
                .collect(),
            cost @ AdditionalCostDefinition::ReturnPermanentsToHand { .. } => self
                .objects_in(self.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .filter(|object| {
                    self.additional_cost_object_matches(player, subject, cost, *object, choices)
                })
                .filter(|object| {
                    !choices
                        .ordered_objects
                        .contains(&ObjectReference::Live(*object))
                })
                .collect(),
            AdditionalCostDefinition::ExilePermanent(predicate) => self
                .objects_in(match predicate {
                    TargetPredicate::SourceControllerZoneCards { zone, .. }
                    | TargetPredicate::ZoneCards { zone, .. }
                        if *zone == vizier_content_magic::AbilityZone::Graveyard =>
                    {
                        self.location(ZoneKind::Graveyard, Some(player))
                    }
                    _ => self.location(ZoneKind::Battlefield, None),
                })
                .iter()
                .copied()
                .filter(|object| {
                    self.exile_cost_object_matches(player, subject, predicate, *object)
                })
                .filter(|object| {
                    !choices
                        .ordered_objects
                        .contains(&ObjectReference::Live(*object))
                })
                .collect(),
            AdditionalCostDefinition::SacrificeAnotherPermanent(predicate) => self
                .pending_sacrifice_objects(player, subject, choices)
                .into_iter()
                .filter(|object| {
                    self.sacrifice_another_cost_object_matches(player, subject, predicate, *object)
                })
                .collect(),
            AdditionalCostDefinition::SacrificePermanents { predicate, .. } => self
                .pending_sacrifice_objects(player, subject, choices)
                .into_iter()
                .filter(|object| {
                    self.sacrifice_cost_object_matches(player, subject, predicate, *object)
                })
                .collect(),
            AdditionalCostDefinition::SacrificeAnyNumber(predicate) => {
                any_number::pending_objects(self, player, subject, predicate, choices)
            }
            AdditionalCostDefinition::TapCreaturesTotalPower { .. } => {
                crew::pending_objects(self, player, subject, choices)
            }
            AdditionalCostDefinition::Blight(amount) => {
                keyword_action_blight::objects(self, player, *amount)
            }
            AdditionalCostDefinition::RevealCardsFromHand { card, count }
                if choices.ordered_objects.len() < usize::from(*count) =>
            {
                self.objects_in(self.location(ZoneKind::Hand, Some(player)))
                    .iter()
                    .copied()
                    .filter(|object| {
                        self.revealed_cost_matches(player, subject, *card, *object)
                            && !choices
                                .ordered_objects
                                .contains(&ObjectReference::Live(*object))
                    })
                    .collect()
            }
            AdditionalCostDefinition::RevealCardsFromHand { .. }
            | AdditionalCostDefinition::RemoveSourceCounters { .. }
            | AdditionalCostDefinition::RemoveAnyCounters { .. }
            | AdditionalCostDefinition::ForecastReveal { .. }
            | AdditionalCostDefinition::Flash(_)
            | AdditionalCostDefinition::Waterbend(_)
            | AdditionalCostDefinition::CraftMaterials(_)
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::PutSourceCounters { .. }
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
            | AdditionalCostDefinition::DiscardMatching { .. }
            | AdditionalCostDefinition::SacrificeGrantingObject
            | AdditionalCostDefinition::UnattachGrantingObject
            | AdditionalCostDefinition::TapGrantingObject
            | AdditionalCostDefinition::ExileGrantingObject
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::BlightX
            | AdditionalCostDefinition::DiscardXCards(_)
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
            | AdditionalCostDefinition::DiscardHand
            | AdditionalCostDefinition::MoveLibraryTop { .. }
            | AdditionalCostDefinition::PayPlayerCounters { .. }
            | AdditionalCostDefinition::Counted { .. }
            | AdditionalCostDefinition::PayLife(_) => Vec::new(),
            AdditionalCostDefinition::ExileCardFromHand {
                color,
                mana_value_x,
                count: _,
            } => self
                .objects_in(self.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .filter(|object| {
                    self.hand_exile_cost_matches(player, subject, *color, *object)
                        && self.hand_exile_value_matches(*mana_value_x, *object, choices)
                })
                .collect(),
            AdditionalCostDefinition::DiscardCard { color, nonmatching } => self
                .objects_in(self.location(ZoneKind::Hand, Some(player)))
                .iter()
                .copied()
                .filter(|object| {
                    self.colored_discard_cost_object_matches(player, *color, *nonmatching, *object)
                })
                .filter(|object| {
                    !choices
                        .ordered_objects
                        .contains(&ObjectReference::Live(*object))
                })
                .collect(),
            AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                count,
                card_types,
                exclude_source,
            } => self.pending_exile_graveyard_objects(
                *count,
                card_types,
                choices,
                Some((player, exclude_source.then_some(subject.object()))),
            ),
            AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, card_types } => {
                self.pending_exile_graveyard_objects(*count, card_types, choices, None)
            }
            AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature } => {
                if !choices.ordered_objects.is_empty() {
                    return Vec::new();
                }
                super::exiled::with_source(self, subject.object(), *creature)
            }
            AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard => {
                if !choices.ordered_objects.is_empty() {
                    return Vec::new();
                }
                super::exiled::candidates(self, player)
            }
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            } => {
                let Some(expected) = self.graveyard_top_colored(
                    player,
                    subject.object(),
                    *count,
                    *color,
                    *exclude_source,
                ) else {
                    return Vec::new();
                };
                if !top_colored_prefix_matches(&expected, &choices.ordered_objects) {
                    return Vec::new();
                }
                expected
                    .get(choices.ordered_objects.len())
                    .copied()
                    .into_iter()
                    .collect()
            }
            AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type) => {
                if !choices.ordered_objects.is_empty() {
                    return Vec::new();
                }
                self.graveyard_top_of_type(player, *card_type)
                    .into_iter()
                    .collect()
            }
            AdditionalCostDefinition::ExileTopCardOfYourGraveyard => {
                if !choices.ordered_objects.is_empty() {
                    return Vec::new();
                }
                self.graveyard_top_object(player)
                    .filter(|object| self.exile_graveyard_object_matches(*object, &[], None, None))
                    .into_iter()
                    .collect()
            }
            AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source } => {
                self.library_bottom_cost_candidates(player, (*count, *source), choices)
            }
            AdditionalCostDefinition::SacrificeTokenSubtype(_)
            | AdditionalCostDefinition::TapPermanent(_)
            | AdditionalCostDefinition::TapPermanentCount { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::PutHandCardOnLibraryTop => {
                self.pending_sacrifice_objects(player, subject, choices)
            }
        }
    }
}

/// Only the actual ordered live objects named by the cost form a valid prefix.
pub(super) fn top_colored_prefix_matches(
    expected: &[ObjectId],
    prefix: &[ObjectReference],
) -> bool {
    prefix.len() <= expected.len()
        && prefix
            .iter()
            .zip(expected)
            .all(|(reference, object)| *reference == ObjectReference::Live(*object))
}

#[cfg(test)]
mod top_colored_tests {
    use super::top_colored_prefix_matches;
    use crate::state::{LastKnownId, ObjectReference};
    use vizier_core::ObjectId;

    #[test]
    fn only_the_exact_live_prefix_is_accepted() {
        let expected = [
            ObjectId::from_parts(1, 1),
            ObjectId::from_parts(2, 1),
            ObjectId::from_parts(3, 1),
        ];
        let live = expected.map(ObjectReference::Live);
        assert!(top_colored_prefix_matches(&expected, &[]));
        assert!(top_colored_prefix_matches(&expected, &live[..1]));
        assert!(top_colored_prefix_matches(&expected, &live));
        assert!(!top_colored_prefix_matches(&expected, &[live[1].clone()]));
        assert!(!top_colored_prefix_matches(
            &expected,
            &[live[0].clone(), live[0].clone()]
        ));
        assert!(!top_colored_prefix_matches(
            &expected,
            &[live[0].clone(), live[2].clone(), live[1].clone()]
        ));
        assert!(!top_colored_prefix_matches(
            &expected,
            &[
                live[0].clone(),
                live[1].clone(),
                live[2].clone(),
                live[0].clone()
            ]
        ));
        assert!(!top_colored_prefix_matches(
            &expected,
            &[ObjectReference::LastKnown(LastKnownId::from_index(1))]
        ));
    }
}
