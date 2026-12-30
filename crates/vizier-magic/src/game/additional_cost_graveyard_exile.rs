//! Shared selection, validation and zone-move planning for graveyard exile costs.
use super::{
    LastKnownId, MagicEngine, ObjectId, ObjectLocation, ObjectReference, ObjectRole, PlayerId,
    RegionPlacement, StackChoices, ZoneChangeRequest, ZoneKind,
};
impl MagicEngine {
    /// Return the top qualifying cards in graveyard order, from top to bottom.
    pub(in crate::game) fn graveyard_top_colored(
        &self,
        player: PlayerId,
        subject: ObjectId,
        count: u16,
        color: vizier_content_magic::ManaColor,
        exclude_source: bool,
    ) -> Option<Vec<ObjectId>> {
        let mut objects = Vec::new();
        for object in self
            .objects_in(self.location(ZoneKind::Graveyard, Some(player)))
            .iter()
            .rev()
            .copied()
        {
            if objects.len() == usize::from(count) {
                break;
            }
            if !self.exile_graveyard_object_matches(
                object,
                &[],
                None,
                Some((player, exclude_source.then_some(subject))),
            ) {
                continue;
            }
            if self
                .current_characteristics(object)
                .ok()?
                .colors
                .contains(color)
            {
                objects.push(object);
            }
        }
        (objects.len() == usize::from(count)).then_some(objects)
    }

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
            Cost::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            } => {
                let expected =
                    self.graveyard_top_colored(player, subject, *count, *color, *exclude_source)?;
                if printed_objects.len() != expected.len()
                    || printed_objects
                        .iter()
                        .zip(&expected)
                        .any(|(reference, object)| reference != &ObjectReference::Live(*object))
                {
                    return None;
                }
                (&[][..], Some((player, exclude_source.then_some(subject))))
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

#[cfg(test)]
mod colored_top_tests {
    use super::*;
    use crate::game::test_support::object_in;
    use crate::{CardPack, PuzzleCard, PuzzleSetup};
    use vizier_content_magic::{AdditionalCostDefinition, ManaColor};
    use vizier_core::MatchId;

    const BOTTOM: &str = "00000000-0000-4000-8000-000000004101";
    const MULTICOLOR: &str = "00000000-0000-4000-8000-000000004102";
    const NONBLACK: &str = "00000000-0000-4000-8000-000000004103";
    const TOP: &str = "00000000-0000-4000-8000-000000004104";
    const SUBJECT: &str = "00000000-0000-4000-8000-000000004105";
    const OPPONENT: &str = "00000000-0000-4000-8000-000000004106";
    const CARDS: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004101","name":"Bottom black","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"colors":["B"],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004102","name":"Black and green","layout":"normal","mana_cost":"{B}{G}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"colors":["B","G"],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004103","name":"Nonblack","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"colors":["W"],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004104","name":"Top black","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"colors":["B"],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004105","name":"Black subject","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"colors":["B"],"produced_mana":null}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000004106","name":"Opponent black","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"You gain 1 life.","keywords":[],"colors":["B"],"produced_mana":null}"#,
    );

    fn board() -> MagicEngine {
        let pack = CardPack::from_json_lines(CARDS).expect("card pack");
        let cards = [BOTTOM, MULTICOLOR, NONBLACK, TOP, SUBJECT, OPPONENT]
            .into_iter()
            .enumerate()
            .map(|(index, oracle)| PuzzleCard {
                definition: pack.id_for_oracle(oracle).expect("card definition"),
                owner: if index == 5 { PlayerId(2) } else { PlayerId(1) },
                zone: ZoneKind::Graveyard,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        MagicEngine::new_puzzle(
            MatchId(*b"color-top-cost-1"),
            [47; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("puzzle engine")
    }

    #[test]
    fn colored_top_selection_uses_live_color_order_and_source_exclusion() {
        let engine = board();
        let id = |oracle| {
            let player = if oracle == OPPONENT {
                PlayerId(2)
            } else {
                PlayerId(1)
            };
            object_in(&engine, Some(player), ZoneKind::Graveyard, oracle)
        };
        let subject = id(SUBJECT);
        assert_eq!(
            engine.graveyard_top_colored(PlayerId(1), subject, 3, ManaColor::Black, true),
            Some(vec![id(TOP), id(MULTICOLOR), id(BOTTOM)])
        );
        assert_eq!(
            engine.graveyard_top_colored(PlayerId(1), subject, 3, ManaColor::Black, false),
            Some(vec![subject, id(TOP), id(MULTICOLOR)])
        );
        assert_eq!(
            engine.graveyard_top_colored(PlayerId(1), subject, 4, ManaColor::Black, true),
            None
        );
        assert_eq!(
            engine.graveyard_top_colored(PlayerId(2), subject, 2, ManaColor::Black, false),
            None
        );
        assert_eq!(
            engine.graveyard_top_colored(PlayerId(1), subject, 0, ManaColor::Black, true),
            Some(vec![])
        );
    }

    #[test]
    fn colored_top_plan_rejects_wrong_order_and_nonqualifying_objects() {
        let engine = board();
        let id = |oracle| {
            let player = if oracle == OPPONENT {
                PlayerId(2)
            } else {
                PlayerId(1)
            };
            object_in(&engine, Some(player), ZoneKind::Graveyard, oracle)
        };
        let subject = id(SUBJECT);
        let cost = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: 3,
            color: ManaColor::Black,
            exclude_source: true,
        };
        let plan = |ids: &[ObjectId]| {
            let references: Vec<_> = ids.iter().copied().map(ObjectReference::Live).collect();
            engine.plan_printed_graveyard_exile_cost(PlayerId(1), subject, &cost, &references, 0)
        };
        assert_eq!(
            plan(&[id(TOP), id(MULTICOLOR), id(BOTTOM)]).map(|moves| moves.len()),
            Some(3)
        );
        assert!(plan(&[id(MULTICOLOR), id(TOP), id(BOTTOM)]).is_none());
        assert!(plan(&[subject, id(TOP), id(MULTICOLOR)]).is_none());
        assert!(plan(&[id(TOP), id(NONBLACK), id(BOTTOM)]).is_none());
        assert!(plan(&[id(TOP), id(MULTICOLOR)]).is_none());
        assert!(plan(&[id(TOP), id(MULTICOLOR), id(OPPONENT)]).is_none());
        assert!(plan(&[id(TOP), id(TOP), id(BOTTOM)]).is_none());
        assert!(plan(&[id(TOP), id(MULTICOLOR), id(BOTTOM), subject]).is_none());

        let include_subject = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: 3,
            color: ManaColor::Black,
            exclude_source: false,
        };
        let references = [subject, id(TOP), id(MULTICOLOR)].map(ObjectReference::Live);
        assert!(
            engine
                .plan_printed_graveyard_exile_cost(
                    PlayerId(1),
                    subject,
                    &include_subject,
                    &references,
                    0
                )
                .is_some()
        );
    }
}
