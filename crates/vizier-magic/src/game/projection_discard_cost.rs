//! A public typed discard cost reveals only its selected printed-card capture.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{
    CastMethod, LastKnownId, ObjectReference, ObjectRole, ObjectState, SpellState,
    StackAbilityKind, StackAbilityState, VisibilityScope,
};
use vizier_content_magic::{ActivationSourceDisposition, AdditionalCostDefinition};

impl MagicEngine {
    pub(in crate::game) fn public_announced_discard_snapshot(&self, id: LastKnownId) -> bool {
        self.public_forecast_source_snapshot(id)
            || self.public_discard_source_snapshot(id)
            || self.public_discard_cost_snapshot(id)
            || self.public_graveyard_cast_discard_snapshot(id)
            || self.public_discard_trigger_snapshot(id)
            || self.public_hand_exile_cost_snapshot(id)
    }

    /// Paying a printed evoke hand-exile cost publicly names the selected card.
    /// The public spell announcement retains that witness after it leaves stack.
    pub(in crate::game) fn public_hand_exile_cost_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let selected = |state: &ObjectState| {
            let ObjectRole::Spell(spell) = &state.role else {
                return false;
            };
            spell.controller == snapshot.effective_owner
                && spell.choices.evoked
                && spell.choices.ordered_objects == [ObjectReference::LastKnown(id)]
                && spell.cost.has_single_additional_object_cost()
                && state
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    .and_then(|card| self.pack.default_face(card))
                    .is_some_and(|face| {
                        face.evoke_cost.is_some()
                            && matches!(
                                face.evoke_additional_costs.as_slice(),
                                [AdditionalCostDefinition::ExileCardFromHand { color }]
                                    if snapshot.characteristics.colors.contains(*color)
                            )
                    })
        };
        let query = self.rules_query();
        self.stack_objects()
            .into_iter()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                    .is_some_and(selected)
            })
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == VisibilityScope::Public
                    && selected(&announcement.object)
            })
    }

    pub(in crate::game) fn public_discard_cost_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let query = self.rules_query();
        let selects = |state: &ObjectState| {
            if let ObjectRole::Spell(spell) = &state.role {
                return spell.controller == snapshot.effective_owner
                    && (self.paid_spell_discard_selection(state, spell, id)
                        || crate::game::blitz_recipient::paid_discard(self, state) == Some(id)
                        || crate::game::escalate_recipient::paid_discard(self, state, id));
            }
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            ability.kind == StackAbilityKind::Activated
                && ability.controller == snapshot.effective_owner
                && self.paid_discard_selection(ability, id)
                && ability
                    .activation_cost
                    .as_ref()
                    .is_some_and(crate::state::LockedCost::has_single_additional_object_cost)
        };
        self.stack_objects().into_iter()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| query.resolution_object(object).or_else(|| query.object(object)).is_some_and(selects))
            // The public announcement remains the disclosure witness after
            // resolution. No private announcing snapshot grants permission.
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == VisibilityScope::Public
                    && selects(&announcement.object)
            })
    }

    fn paid_spell_discard_selection(
        &self,
        state: &ObjectState,
        spell: &SpellState,
        id: LastKnownId,
    ) -> bool {
        let selected = &spell.choices.ordered_objects;
        let [ObjectReference::LastKnown(first), remaining @ ..] = selected.as_slice() else {
            return false;
        };
        // The printed cost precedes any other chosen object cost in the lock.
        *first == id
            && spell.cast_via != CastMethod::Copy
            && !remaining.contains(&ObjectReference::LastKnown(id))
            && spell
                .cost
                .additional_object_cost_group_count(ActivationSourceDisposition::None)
                == Some(selected.len())
            && state
                .representation
                .card_like()
                .and_then(|card| self.pack.spell_ability_definition_for_face(card.face.face))
                .is_some_and(|definition| {
                    definition.additional_costs == [AdditionalCostDefinition::DiscardChosenCard]
                })
    }

    fn paid_discard_selection(&self, ability: &StackAbilityState, id: LastKnownId) -> bool {
        let Some(definition) = self.pack.catalog().ability(ability.definition) else {
            return false;
        };
        let [cost] = definition.additional_costs.as_slice() else {
            return false;
        };
        let selected = &ability.choices.ordered_objects;
        match cost {
            AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::DiscardCard { .. } => {
                selected == &[ObjectReference::LastKnown(id)]
            }
            AdditionalCostDefinition::DiscardPermanentsOfType {
                count,
                permanent_type,
            } => {
                let Some(card_type) = self
                    .pack
                    .catalog()
                    .registries
                    .card_types
                    .id_for(permanent_type.oracle_name())
                else {
                    return false;
                };
                *count > 0
                    && selected.len() == usize::from(*count)
                    && selected.contains(&ObjectReference::LastKnown(id))
                    && selected.iter().enumerate().all(|(index, reference)| {
                        let ObjectReference::LastKnown(retained) = reference else {
                            return false;
                        };
                        !selected[..index].contains(reference)
                            && self
                                .printed_hand_snapshot(*retained)
                                .is_some_and(|snapshot| {
                                    snapshot.effective_owner == ability.controller
                                        && snapshot
                                            .characteristics
                                            .type_line
                                            .card_types
                                            .contains(&card_type)
                                })
                    })
            }
            AdditionalCostDefinition::Flash(_)
            | AdditionalCostDefinition::Waterbend(_)
            | AdditionalCostDefinition::Behold { .. }
            | AdditionalCostDefinition::CraftMaterials(_)
            | AdditionalCostDefinition::ReturnUnblockedAttacker
            | AdditionalCostDefinition::ForecastReveal { .. }
            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
            | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
            | AdditionalCostDefinition::SacrificeAttachedCreature
            | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
            | AdditionalCostDefinition::SacrificePermanent(_)
            | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
            | AdditionalCostDefinition::ExilePermanent(_)
            | AdditionalCostDefinition::ExileCardFromHand { .. }
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
            | AdditionalCostDefinition::SacrificePermanents { .. }
            | AdditionalCostDefinition::SacrificeAnyNumber(_)
            | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
            | AdditionalCostDefinition::SacrificeTokenSubtype(_)
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::PutSourceCounters { .. }
            | AdditionalCostDefinition::RemoveSourceCounters { .. }
            | AdditionalCostDefinition::RemoveCounters { .. }
            | AdditionalCostDefinition::Blight(_)
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
            | AdditionalCostDefinition::TapPermanent(_)
            | AdditionalCostDefinition::TapPermanentCount { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::PayLife(_) => false,
        }
    }
}

#[cfg(test)]
#[path = "projection_discard_cost_tests.rs"]
mod tests;
