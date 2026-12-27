//! Shared selection, validation and zone-move planning for graveyard exile costs.
use super::{
    LastKnownId, MagicEngine, ObjectId, ObjectLocation, ObjectReference, ObjectRole, PlayerId,
    RegionPlacement, StackChoices, ZoneChangeRequest, ZoneKind,
};
impl MagicEngine {
    pub(super) fn plan_printed_graveyard_exile_cost(
        &self,
        player: PlayerId,
        subject: ObjectId,
        cost: &vizier_content_magic::AdditionalCostDefinition,
        printed_objects: &[ObjectReference],
        preceding_zone_changes: usize,
    ) -> Option<Vec<(usize, ZoneChangeRequest, LastKnownId)>> {
        use vizier_content_magic::AdditionalCostDefinition as Cost;
        let (card_types, your_other) = match cost {
            Cost::CollectEvidence(_) => (&[][..], None),
            Cost::ExileCardsFromSingleGraveyard { card_types, .. } => (card_types.as_slice(), None),
            Cost::ExileTopTypedCardOfYourGraveyard(card_type) => {
                let [ObjectReference::Live(object)] = printed_objects else {
                    return None;
                };
                if self.graveyard_top_of_type(player, *card_type) != Some(*object) {
                    return None;
                }
                (std::slice::from_ref(card_type), None)
            }
            Cost::ExileTopCardOfYourGraveyard => {
                let [ObjectReference::Live(object)] = printed_objects else {
                    return None;
                };
                if self.graveyard_top_object(player) != Some(*object) {
                    return None;
                }
                (&[][..], None)
            }
            Cost::ExileCardsFromYourGraveyard {
                card_types,
                exclude_source,
                ..
            } => (
                card_types.as_slice(),
                Some((player, exclude_source.then_some(subject))),
            ),
            Cost::DiscardXCards(_)
            | Cost::BlightX
            | Cost::Counted { .. }
            | Cost::ExileXCardsFromYourGraveyard
            | Cost::PutOpponentExiledCardIntoGraveyard
            | Cost::PutExiledWithSourceIntoGraveyard { .. }
            | Cost::Flash(_)
            | Cost::Waterbend(_)
            | Cost::PutSourceCounters { .. }
            | Cost::RemoveSourceCounters { .. }
            | Cost::RemoveCounters { .. }
            | Cost::Behold { .. }
            | Cost::CraftMaterials(_)
            | Cost::DiscardPermanentsOfType { .. }
            | Cost::DiscardMatching { .. }
            | Cost::Alternatives { .. }
            | Cost::RemoveCountersExact { .. }
            | Cost::RemoveAnyCounters { .. }
            | Cost::ReturnUnblockedAttacker
            | Cost::ForecastReveal { .. }
            | Cost::RevealSourceReturnUnblockedAttacker
            | Cost::SacrificeArtifactEnchantmentOrToken
            | Cost::SacrificeCreaturePowerAtLeast(_)
            | Cost::SacrificeAttachedCreature
            | Cost::SacrificePermanent(_)
            | Cost::SacrificePermanentOrPay { .. }
            | Cost::SacrificePermanentOrPayMana { .. }
            | Cost::SacrificePermanentWithManaValue { .. }
            | Cost::ExileCardFromHand { .. }
            | Cost::RevealCardsFromHand { .. }
            | Cost::SacrificeGrantingObject
            | Cost::UnattachGrantingObject
            | Cost::TapGrantingObject
            | Cost::ExileGrantingObject
            | Cost::ExilePermanent(_)
            | Cost::SacrificeAnotherPermanent(_)
            | Cost::SacrificePermanents { .. }
            | Cost::SacrificeAnyNumber(_)
            | Cost::ReturnPermanentsToHand { .. }
            | Cost::DiscardChosenCard
            | Cost::PutHandCardOnLibraryTop
            | Cost::GraveyardCardsToLibraryBottom { .. }
            | Cost::SacrificeTokenSubtype(_)
            | Cost::TapAttachedPermanent
            | Cost::Blight(_)
            | Cost::ExertSource
            | Cost::TapPermanent(_)
            | Cost::TapPermanentCount { .. }
            | Cost::UntapPermanentCount { .. }
            | Cost::TapCreaturesTotalPower { .. }
            | Cost::DiscardLastCardDrawnThisTurn
            | Cost::DiscardRandomCards(_)
            | Cost::GainLife { .. }
            | Cost::EachOtherPlayerGainsLife(_)
            | Cost::DiscardHand
            | Cost::MoveLibraryTop { .. }
            | Cost::PayPlayerCounters { .. }
            | Cost::PayLife(_)
            | Cost::DiscardCard { .. } => return None,
        };
        self.plan_exile_graveyard_cost(
            u16::try_from(printed_objects.len()).ok()?,
            card_types,
            printed_objects,
            preceding_zone_changes,
            your_other,
        )
    }

    pub(super) fn pending_exile_graveyard_objects(
        &self,
        count: u16,
        card_types: &[vizier_content_magic::CardTypeId],
        choices: &StackChoices,
        your_other: Option<(PlayerId, Option<ObjectId>)>,
    ) -> Vec<ObjectId> {
        if choices.ordered_objects.len() >= usize::from(count) {
            return Vec::new();
        }
        let expected_location = if choices.ordered_objects.is_empty() {
            None
        } else {
            let ObjectReference::Live(first) = choices.ordered_objects[0] else {
                return Vec::new();
            };
            let Some(state) = self.state.objects().get(first) else {
                return Vec::new();
            };
            Some(state.location)
        };
        self.players()
            .into_iter()
            .flat_map(|player| {
                self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
                    .iter()
                    .copied()
            })
            .filter(|object| {
                self.exile_graveyard_object_matches(
                    *object,
                    card_types,
                    expected_location,
                    your_other,
                ) && !choices
                    .ordered_objects
                    .contains(&ObjectReference::Live(*object))
            })
            .collect()
    }

    pub(super) fn exile_graveyard_cost_objects_satisfied(
        &self,
        count: u16,
        card_types: &[vizier_content_magic::CardTypeId],
        choices: &[ObjectReference],
        your_other: Option<(PlayerId, Option<ObjectId>)>,
    ) -> bool {
        if choices.len() != usize::from(count) || count == 0 {
            return false;
        }
        let mut location = None;
        for (index, reference) in choices.iter().enumerate() {
            let ObjectReference::Live(object) = reference else {
                return false;
            };
            if choices[..index].contains(reference) {
                return false;
            }
            let Some(state) = self.state.objects().get(*object) else {
                return false;
            };
            if !self.exile_graveyard_object_matches(*object, card_types, location, your_other) {
                return false;
            }
            location = Some(state.location);
        }
        true
    }

    pub(super) fn exile_graveyard_object_matches(
        &self,
        object: ObjectId,
        card_types: &[vizier_content_magic::CardTypeId],
        expected_location: Option<ObjectLocation>,
        your_other: Option<(PlayerId, Option<ObjectId>)>,
    ) -> bool {
        let Some(state) = self.state.objects().get(object) else {
            return false;
        };
        let in_graveyard = self
            .active_game()
            .regions
            .get(state.location.region)
            .is_some_and(|region| region.kind == ZoneKind::Graveyard);
        in_graveyard
            && your_other.is_none_or(|(player, subject)| {
                Some(object) != subject
                    && self.owner(object) == Some(player)
                    && state.location == self.location(ZoneKind::Graveyard, Some(player))
            })
            && expected_location.is_none_or(|location| location == state.location)
            && matches!(state.role, ObjectRole::ZoneCard)
            && state
                .representation
                .card_like()
                .is_some_and(|card| card.card_definition().is_some())
            && (card_types.is_empty()
                || card_types.iter().any(|card_type| {
                    super::super::query::object_card_has_type(self, object, Some(*card_type))
                }))
    }

    pub(in crate::game) fn plan_exile_graveyard_cost(
        &self,
        count: u16,
        card_types: &[vizier_content_magic::CardTypeId],
        printed_objects: &[ObjectReference],
        preceding_zone_changes: usize,
        your_other: Option<(PlayerId, Option<ObjectId>)>,
    ) -> Option<Vec<(usize, ZoneChangeRequest, LastKnownId)>> {
        if !self.exile_graveyard_cost_objects_satisfied(
            count,
            card_types,
            printed_objects,
            your_other,
        ) {
            return None;
        }
        printed_objects
            .iter()
            .enumerate()
            .map(|(index, reference)| {
                let ObjectReference::Live(object) = reference else {
                    return None;
                };
                let lki_index = self
                    .state
                    .last_known
                    .len()
                    .checked_add(preceding_zone_changes)?
                    .checked_add(index)?;
                Some((
                    index,
                    ZoneChangeRequest::move_to(
                        *object,
                        self.state.active_game_id(),
                        self.location(ZoneKind::Exile, None),
                        RegionPlacement::Top,
                        ObjectRole::ZoneCard,
                    ),
                    LastKnownId::from_index(u32::try_from(lki_index).ok()?),
                ))
            })
            .collect()
    }
}
