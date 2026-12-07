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
            cost @ AdditionalCostDefinition::RemoveCounters { .. } => {
                super::counter_removal::objects(self, player, cost, choices).contains(&object)
            }
            AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken => {
                super::super::bargain::matches(self, player, object)
            }
            AdditionalCostDefinition::Behold { subtype, .. } => {
                super::behold::matches(self, player, subject, *subtype, object)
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
                self.sacrifice_cost_object_matches(player, subject, predicate, object)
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
            AdditionalCostDefinition::ExileCardFromHand { color } => {
                self.hand_exile_cost_matches(player, subject, *color, object)
            }
            AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard => self
                .exile_graveyard_object_matches(
                    object,
                    &[],
                    None,
                    Some((player, Some(subject.object()))),
                ),
            AdditionalCostDefinition::ExileCardsFromYourGraveyard { exclude_source, .. } => self
                .exile_graveyard_object_matches(
                    object,
                    &[],
                    None,
                    Some((player, exclude_source.then_some(subject.object()))),
                ),
            AdditionalCostDefinition::ExileTopCardOfYourGraveyard => {
                self.graveyard_top_object(player) == Some(object)
                    && self.exile_graveyard_object_matches(object, &[], None, None)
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
            | AdditionalCostDefinition::PayLife(_)
            | AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::DiscardCard { .. } => false,
            AdditionalCostDefinition::DiscardPermanentsOfType { permanent_type, .. } => {
                self.objects_in(self.location(crate::state::ZoneKind::Hand, Some(player)))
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
