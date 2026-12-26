//! Announced X bounds for typed nonmana casting costs.
use super::{
    AdditionalCostDefinition, CheckedI64, ChosenXCostRange, MagicEngine, NumberExpr,
    NumberVariable, ObjectReference, PlayerId, StackChoices, ZoneKind,
};
impl MagicEngine {
    pub(in crate::game) fn chosen_x_additional_cost_range(
        &self,
        player: PlayerId,
        subject: crate::game::in_flight::InFlightSubject,
    ) -> Option<ChosenXCostRange> {
        if let Some(range) = super::super::surge::hand_value_range(self, player, subject) {
            return Some(range);
        }
        // The parts of a flashback cost count X for that cast alone.
        let flashback = self.flashback_x_parts(subject);
        let ability = self.ability_for_subject(subject)?;
        let costs = flashback.unwrap_or(&ability.additional_costs);
        if costs.iter().any(|cost| {
            matches!(cost, AdditionalCostDefinition::Counted { amount, .. }
                    if *amount != vizier_content_magic::CostAmount::AnyNumberBesideX)
        }) {
            return super::counted::range(self, player, subject, costs);
        }
        match costs {
            [
                AdditionalCostDefinition::RemoveSourceCounters {
                    counter,
                    count: NumberExpr::Variable(NumberVariable::ChosenX),
                },
            ] => Some(ChosenXCostRange {
                minimum: 0,
                maximum: super::source_counters::maximum(self, player, subject, *counter)?,
                values: None,
            }),
            [cost @ AdditionalCostDefinition::RemoveCounters { minimum, .. }] => {
                Some(ChosenXCostRange {
                    minimum: i64::from(*minimum),
                    maximum: super::counter_removal::maximum(self, player, cost)?,
                    values: None,
                })
            }
            [AdditionalCostDefinition::BlightX | AdditionalCostDefinition::DiscardXCards(_)] => {
                Some(ChosenXCostRange {
                    minimum: 0,
                    maximum: super::discard_x::maximum(self, player, subject)?,
                    values: None,
                })
            }
            [AdditionalCostDefinition::ExileXCardsFromYourGraveyard] => {
                let maximum = self
                    .pending_exile_graveyard_objects(
                        u16::MAX,
                        &[],
                        &StackChoices::default(),
                        Some((player, Some(subject.object()))),
                    )
                    .len();
                Some(ChosenXCostRange {
                    minimum: 0,
                    maximum: i64::try_from(maximum).ok()?,
                    values: None,
                })
            }
            [AdditionalCostDefinition::PayLife(NumberExpr::Variable(NumberVariable::ChosenX))] => {
                let life = self.player(player)?.life.get().max(0);
                Some(ChosenXCostRange {
                    minimum: 0,
                    maximum: life,
                    values: None,
                })
            }
            [
                AdditionalCostDefinition::ReturnPermanentsToHand {
                    predicate,
                    count: NumberExpr::Variable(NumberVariable::ChosenX),
                },
            ] => {
                let maximum = self
                    .objects_in(self.location(ZoneKind::Battlefield, None))
                    .iter()
                    .filter(|object| {
                        self.sacrifice_cost_object_matches(player, subject, predicate, **object)
                    })
                    .count();
                Some(ChosenXCostRange {
                    minimum: 0,
                    maximum: i64::try_from(maximum).ok()?,
                    values: None,
                })
            }
            [
                AdditionalCostDefinition::SacrificePermanentWithManaValue {
                    predicate,
                    mana_value: NumberExpr::Variable(NumberVariable::ChosenX),
                },
            ] => {
                let mut values = self
                    .objects_in(self.location(ZoneKind::Battlefield, None))
                    .iter()
                    .filter(|object| {
                        self.sacrifice_cost_object_matches(player, subject, predicate, **object)
                    })
                    .filter_map(|object| {
                        self.rules_query()
                            .object_reference_mana_value(&ObjectReference::Live(*object))
                            .map(CheckedI64::get)
                    })
                    .collect::<Vec<_>>();
                values.sort_unstable();
                values.dedup();
                Some(ChosenXCostRange {
                    minimum: *values.first().unwrap_or(&1),
                    maximum: *values.last().unwrap_or(&0),
                    values: Some(values),
                })
            }
            [cost @ AdditionalCostDefinition::DiscardMatching { count: 1, object }]
                if object
                    .inputs
                    .contains(&vizier_content_magic::TargetPredicateInput::ChosenX) =>
            {
                Some(self.discard_value_range(player, subject, cost))
            }
            _ => None,
        }
    }

    /// The parts of the flashback cost that this cast pays, where the
    /// announced X counts them. The printed mana cost, and its {X}, is not
    /// paid then (rules 107.3a and 601.2b).
    pub(in crate::game) fn flashback_x_parts(
        &self,
        subject: crate::game::in_flight::InFlightSubject,
    ) -> Option<&[AdditionalCostDefinition]> {
        let crate::game::in_flight::InFlightSubject::Cast(object) = subject else {
            return None;
        };
        let parts = &super::super::flashback::face(self, object)?.flashback_additional_costs;
        parts
            .iter()
            .any(|cost| {
                matches!(cost, AdditionalCostDefinition::Counted { amount, .. }
                    if *amount == vizier_content_magic::CostAmount::ChosenX)
                    || matches!(cost, AdditionalCostDefinition::DiscardXCards(_))
            })
            .then_some(parts.as_slice())
    }

    /// The mana values of the cards that the payer can discard, in order. One
    /// pass over the hand.
    fn discard_value_range(
        &self,
        player: PlayerId,
        subject: crate::game::in_flight::InFlightSubject,
        cost: &AdditionalCostDefinition,
    ) -> ChosenXCostRange {
        let mut values = self
            .pending_typed_discard_objects(player, subject, cost, &StackChoices::default())
            .into_iter()
            .filter_map(|card| self.hand_card_mana_value(card))
            .collect::<Vec<_>>();
        values.sort_unstable();
        values.dedup();
        ChosenXCostRange {
            minimum: *values.first().unwrap_or(&1),
            maximum: *values.last().unwrap_or(&0),
            values: Some(values),
        }
    }
}
