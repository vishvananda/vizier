use super::keyword_action_blight::matches as blight_matches;
use super::{
    AdditionalCostDefinition, MagicEngine, NumberExpr, ObjectId, ObjectRole, PlayerId,
    StackChoices, ZoneKind,
};

impl MagicEngine {
    pub(super) fn return_cost_objects_match(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        cost: &AdditionalCostDefinition,
        choices: &StackChoices,
    ) -> bool {
        use crate::state::ObjectReference;
        if let AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count,
            color,
            exclude_source,
        } = cost
        {
            return self
                .graveyard_top_colored(player, subject.object(), *count, *color, *exclude_source)
                .is_some_and(|ordered| {
                    ordered.len() == usize::from(*count)
                        && choices.ordered_objects.len() <= ordered.len()
                        && choices
                            .ordered_objects
                            .iter()
                            .zip(ordered)
                            .all(|(reference, id)| *reference == ObjectReference::Live(id))
                });
        }
        choices
            .ordered_objects
            .iter()
            .enumerate()
            .all(|(index, reference)| {
                matches!(reference, ObjectReference::Live(object)
                if !choices.ordered_objects[..index].contains(reference)
                    && self.additional_cost_object_matches(player, subject, cost, *object, choices))
            })
    }

    pub(in crate::game) fn additional_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        cost: &AdditionalCostDefinition,
        object: ObjectId,
        choices: &StackChoices,
    ) -> bool {
        match cost {
            AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(power) => {
                super::super::casualty::matches(self, player, *power, object)
            }
            AdditionalCostDefinition::SacrificeAttachedCreature => {
                super::attached_sacrifice::matches(self, player, subject, object)
            }
            cost @ (AdditionalCostDefinition::RemoveCounters { .. }
            | AdditionalCostDefinition::RemoveCountersExact { .. }) => {
                super::counter_removal::objects(self, player, cost, choices).contains(&object)
            }
            AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken => {
                super::super::bargain::matches(self, player, object)
            }
            AdditionalCostDefinition::Behold { quality, .. } => {
                super::behold::matches(self, player, subject, *quality, object)
            }
            AdditionalCostDefinition::Blight(amount) => {
                blight_matches(self, player, *amount, object)
            }
            AdditionalCostDefinition::ReturnUnblockedAttacker
            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker => {
                self.unblocked_attacker_cost_matches(player, subject, object)
            }
            AdditionalCostDefinition::SacrificePermanent(predicate)
            | AdditionalCostDefinition::SacrificePermanentOrPay { predicate, .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, .. }
            | AdditionalCostDefinition::SacrificePermanents { predicate, .. }
            | AdditionalCostDefinition::SacrificeAnyNumber(predicate) => {
                self.sacrifice_cost_object_matches(player, subject, predicate, object)
            }
            AdditionalCostDefinition::ReturnPermanentsToHand { predicate, .. } => {
                self.controlled_cost_object_matches(player, subject, predicate, object)
                    || super::super::web_slinging::can_tap_for_return(
                        self, player, subject, choices, object,
                    )
            }
            AdditionalCostDefinition::SacrificePermanentWithManaValue {
                predicate,
                mana_value,
            } => {
                self.sacrifice_cost_object_matches(player, subject, predicate, object)
                    && self.additional_cost_mana_value_matches(object, mana_value, choices)
            }
            AdditionalCostDefinition::ExileCardFromHand {
                color,
                mana_value_x,
                count: _,
            } => {
                self.hand_exile_cost_matches(player, subject, *color, object)
                    && self.hand_exile_value_matches(*mana_value_x, object, choices)
            }
            AdditionalCostDefinition::RevealCardsFromHand { card, .. } => {
                self.revealed_cost_matches(player, subject, *card, object)
            }
            AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard => self
                .exile_graveyard_object_matches(
                    object,
                    &[],
                    None,
                    Some((player, Some(subject.object()))),
                ),
            AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                card_types,
                exclude_source,
                ..
            } => self.exile_graveyard_object_matches(
                object,
                card_types,
                None,
                Some((player, exclude_source.then_some(subject.object()))),
            ),
            AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature } => {
                super::exiled::with_source(self, subject.object(), *creature).contains(&object)
            }
            AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard => {
                super::exiled::matches(self, player, object)
            }
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            } => self
                .graveyard_top_colored(player, subject.object(), *count, *color, *exclude_source)
                .is_some_and(|objects| {
                    objects.len() == usize::from(*count)
                        && choices.ordered_objects.len() < objects.len()
                        && choices
                            .ordered_objects
                            .iter()
                            .zip(&objects)
                            .all(|(reference, id)| {
                                *reference == crate::state::ObjectReference::Live(*id)
                            })
                        && objects.get(choices.ordered_objects.len()) == Some(&object)
                }),
            AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type) => {
                self.graveyard_top_of_type(player, *card_type) == Some(object)
            }
            AdditionalCostDefinition::ExileTopCardOfYourGraveyard => {
                self.graveyard_top_object(player) == Some(object)
                    && self.exile_graveyard_object_matches(object, &[], None, None)
            }
            AdditionalCostDefinition::GraveyardCardsToLibraryBottom { source, .. } => {
                self.library_bottom_cost_matches(player, subject, *source, object)
            }
            AdditionalCostDefinition::ExilePermanent(predicate) => {
                self.exile_cost_object_matches(player, subject, predicate, object)
            }
            AdditionalCostDefinition::SacrificeAnotherPermanent(predicate) => {
                self.sacrifice_another_cost_object_matches(player, subject, predicate, object)
            }
            AdditionalCostDefinition::SacrificeTokenSubtype(subtype) => {
                self.sacrifice_token_cost_object_matches(player, subject, *subtype, object)
            }
            AdditionalCostDefinition::RemoveSourceCounters { .. }
            | AdditionalCostDefinition::RemoveAnyCounters { .. }
            | AdditionalCostDefinition::Flash(_)
            | AdditionalCostDefinition::Waterbend(_)
            | AdditionalCostDefinition::CraftMaterials(_)
            | AdditionalCostDefinition::TapPermanent(_)
            | AdditionalCostDefinition::TapPermanentCount { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::ForecastReveal { .. }
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::PutSourceCounters { .. }
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
            | AdditionalCostDefinition::DiscardHand
            | AdditionalCostDefinition::MoveLibraryTop { .. }
            | AdditionalCostDefinition::PayPlayerCounters { .. }
            | AdditionalCostDefinition::PayLife(_)
            | AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::PutHandCardOnLibraryTop
            | AdditionalCostDefinition::BlightX
            | AdditionalCostDefinition::DiscardXCards(_)
            | AdditionalCostDefinition::Counted { .. }
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::DiscardCard { .. }
            | AdditionalCostDefinition::SacrificeGrantingObject
            | AdditionalCostDefinition::UnattachGrantingObject
            | AdditionalCostDefinition::TapGrantingObject
            | AdditionalCostDefinition::ExileGrantingObject => false,
            cost @ AdditionalCostDefinition::Alternatives { .. } => {
                super::alternatives::admits(self, player, subject, cost, object)
            }
            AdditionalCostDefinition::DiscardMatching {
                object: matching, ..
            } => {
                let chosen =
                    super::super::query_target_bounds::selection(matching, &choices.variables);
                let matching = chosen.as_ref().unwrap_or(matching);
                super::chosen_discard::eligible(self, player, subject, object)
                    && self.additional_cost_card_matches(player, subject, matching, object)
            }
            AdditionalCostDefinition::DiscardPermanentsOfType { permanent_type, .. } => {
                // A spell is on the stack while its costs are paid (601.2a).
                !matches!(subject,
                    super::super::in_flight::InFlightSubject::Cast(spell)
                        | super::super::in_flight::InFlightSubject::CastBack(spell)
                        if spell == object)
                    && self
                        .objects_in(self.location(crate::state::ZoneKind::Hand, Some(player)))
                        .contains(&object)
                    && crate::game::evaluator::RuntimeQueries::object_has_permanent_type(
                        &self.rules_query(),
                        &crate::state::ObjectReference::Live(object),
                        *permanent_type,
                    )
                    .unwrap_or(false)
            }
        }
    }
}

impl MagicEngine {
    /// The payer is "you" and the source is the ability's source (602.2).
    pub(super) fn additional_cost_card_matches(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        matching: &vizier_content_magic::SelectionPredicateDefinition,
        object: ObjectId,
    ) -> bool {
        let source =
            super::additional_cost_source_object(subject).map(crate::state::ObjectReference::Live);
        let substitutions = source
            .as_ref()
            .map(|source| super::super::text_words::substitutions(self, source))
            .unwrap_or_default();
        super::super::query::bound_predicate_holds(
            self.rules_query(),
            player,
            source.as_ref(),
            &crate::state::ObjectReference::Live(object),
            (&matching.predicate, &matching.inputs),
            &substitutions,
        )
    }

    pub(super) fn pending_typed_discard_objects(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        cost: &AdditionalCostDefinition,
        choices: &StackChoices,
    ) -> Vec<ObjectId> {
        self.objects_in(self.location(crate::state::ZoneKind::Hand, Some(player)))
            .iter()
            .copied()
            .filter(|object| {
                self.additional_cost_object_matches(player, subject, cost, *object, choices)
                    && !choices
                        .ordered_objects
                        .contains(&crate::state::ObjectReference::Live(*object))
            })
            .collect()
    }
}

impl MagicEngine {
    pub(super) fn additional_cost_mana_value_matches(
        &self,
        object: ObjectId,
        mana_value: &NumberExpr,
        choices: &StackChoices,
    ) -> bool {
        let comparison = vizier_content_magic::TargetNumericComparison {
            role: vizier_content_magic::TargetObjectRole::Permanent,
            required_types: Vec::new(),
            value: vizier_content_magic::TargetNumericValue::ManaValue,
            comparison: vizier_content_magic::TargetComparison::Equal,
            operand: mana_value.clone(),
        };
        super::super::query::numeric_target_matches(
            self.rules_query(),
            object,
            &comparison,
            Some(&choices.variables),
        )
    }

    pub(super) fn colored_discard_cost_object_matches(
        &self,
        player: PlayerId,
        color: vizier_content_magic::ManaColor,
        nonmatching: bool,
        object: ObjectId,
    ) -> bool {
        let in_hand = self.state.objects().get(object).is_some_and(|state| {
            state.location == self.location(ZoneKind::Hand, Some(player))
                && matches!(&state.role, ObjectRole::ZoneCard)
        });
        let colors = self
            .current_characteristics(object)
            .ok()
            .map(|value| value.colors);
        in_hand
            && colors
                .as_ref()
                .is_some_and(|colors| colors.contains(color) != nonmatching)
    }
}
