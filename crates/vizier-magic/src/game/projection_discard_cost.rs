//! A public typed discard cost reveals only its selected printed-card capture.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{
    CastMethod, EffectKind, LastKnownId, ObjectReference, ObjectRole, ObjectState, RuleQueryKind,
    RulesSource, SpellState, StackAbilityKind, StackAbilityState, VisibilityScope,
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
            || self.public_printed_hand_cost_snapshot(id)
            || self.public_hand_mana_source_snapshot(id)
            || self.public_hand_token_source_snapshot(id)
            || self.public_linked_hand_exile_snapshot(id)
            || self.public_copy_source_snapshot(id)
            || self.public_exiled_source_snapshot(id)
            || self.public_beheld_hand_snapshot(id)
    }

    /// A card that a spell revealed from a hand to behold it was public in
    /// that hand (rule 701.20a). The spell's announcement still names it after
    /// it leaves, and its last known information gives its values (608.2h).
    pub(in crate::game) fn public_beheld_hand_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let selected = |state: &ObjectState| {
            let ObjectRole::Spell(spell) = &state.role else {
                return false;
            };
            // The first object of a behold is its witness.
            spell.controller == snapshot.effective_owner
                && spell.choices.ordered_objects.first() == Some(&ObjectReference::LastKnown(id))
                && self.beholds_in_hand(state, spell)
        };
        let query = self.rules_query();
        self.stack_objects()
            .iter()
            .copied()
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

    /// The printed cost, or the cost of the chosen form of a branching spell,
    /// beholds a card that stays where it is.
    fn beholds_in_hand(&self, state: &ObjectState, spell: &SpellState) -> bool {
        let Some(ability) = state
            .representation
            .card_like()
            .filter(|_| spell.cast_via != CastMethod::Copy)
            .and_then(|card| self.pack.spell_ability_definition_for_face(card.face.face))
        else {
            return false;
        };
        let printed = ability.additional_costs.as_slice();
        let costs = ability
            .mode_choice
            .as_ref()
            .and_then(|choice| {
                crate::game::casting_branch::selected_mode_cost(choice, &spell.choices)
            })
            .filter(|_| printed.is_empty())
            .map_or(printed, |cost| cost.additional_costs.as_slice());
        crate::game::additional_cost::behold::paid_witness(costs, &spell.choices)
    }

    /// The source that an activation exiled from a hand as its cost went to
    /// exile face up (rule 406.3), and the announced ability names it.
    fn public_exiled_source_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let query = self.rules_query();
        let selects = |state: &ObjectState| {
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            ability.kind == StackAbilityKind::Activated
                && ability.controller == snapshot.effective_owner
                && ability.source == ObjectReference::LastKnown(id)
                && self
                    .pack
                    .catalog()
                    .ability(ability.definition)
                    .and_then(|definition| definition.activation.as_ref())
                    .is_some_and(|activation| {
                        activation.source_disposition == ActivationSourceDisposition::Exile
                    })
        };
        self.stack_objects()
            .iter()
            .copied()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                    .is_some_and(selects)
            })
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == VisibilityScope::Public
                    && selects(&announcement.object)
            })
            || self.exiled_source_has_a_permission(id)
    }

    /// The permission to cast the card from exile names the hand object that
    /// it was, after the ability that exiled it has left the stack. Only a
    /// card with such a cost is disclosed this way.
    fn exiled_source_has_a_permission(&self, id: LastKnownId) -> bool {
        let exiles_itself = self
            .printed_hand_snapshot(id)
            .and_then(|snapshot| {
                let card = self.rules_query().last_known(id)?;
                let face = card.object.representation.card_like()?.face.face;
                Some((snapshot, self.pack.catalog().face(face)?))
            })
            .is_some_and(|(_, face)| {
                face.abilities.iter().any(|ability| {
                    self.pack
                        .catalog()
                        .ability(*ability)
                        .and_then(|definition| definition.activation.as_ref())
                        .is_some_and(|activation| {
                            activation.source_disposition == ActivationSourceDisposition::Exile
                        })
                })
            });
        exiles_itself
            && self.rules_query().effects().any(|(_, effect)| {
                effect.source == RulesSource::Object(ObjectReference::LastKnown(id))
                    && matches!(
                        &effect.kind,
                        EffectKind::Query(query) if query.kind == RuleQueryKind::Permission
                    )
            })
    }

    /// A permanent on the battlefield whose copy layer names a last-known
    /// snapshot of a copied card (rules 608.2h and 707.2). The isolated
    /// capture exposes no hidden ordering or physical successor.
    fn public_copy_source_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.rules_query().last_known(id) else {
            return false;
        };
        self.state.objects().iter().any(|(_, object)| {
            matches!(&object.role, crate::state::ObjectRole::Permanent(_))
                && object.game == snapshot.game
                && object
                    .representation
                    .card_like()
                    .and_then(|card| card.copy.as_ref())
                    .is_some_and(|copy| {
                        std::iter::once(&**copy)
                            .chain(&copy.beneath)
                            .any(|layer| layer.copied_from == ObjectReference::LastKnown(id))
                    })
        })
    }

    /// A card that an "until this leaves" effect exiled from a hand went there
    /// face up (rule 406.3), and the record of its return names it.
    fn public_linked_hand_exile_snapshot(&self, id: LastKnownId) -> bool {
        self.printed_hand_snapshot(id).is_some()
            && self.rules_query().effects().any(|(_, effect)| {
                matches!(
                    &effect.kind,
                    crate::state::EffectKind::Scheduled(scheduled)
                        if crate::game::linked_exile::returns_exiled_cards(scheduled.operation)
                ) && effect.captured
                    == [crate::state::TypedValue::Object(
                        ObjectReference::LastKnown(id),
                    )]
            })
    }

    /// A card discarded or exiled from hand to pay a printed additional or
    /// alternative cost is named by that payment. The public spell
    /// announcement retains the witness after it leaves the stack.
    pub(in crate::game) fn public_printed_hand_cost_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let selected = |state: &ObjectState| {
            let ObjectRole::Spell(spell) = &state.role else {
                return false;
            };
            spell.controller == snapshot.effective_owner
                && self.paid_printed_hand_slot(state, spell, id)
        };
        let query = self.rules_query();
        self.stack_objects()
            .iter()
            .copied()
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

    /// The spell's pinned cost list names the slot of each chosen card. A list
    /// that any other cost extends at announcement discloses nothing.
    fn paid_printed_hand_slot(
        &self,
        state: &ObjectState,
        spell: &SpellState,
        id: LastKnownId,
    ) -> bool {
        if spell.cast_via == CastMethod::Copy {
            return false;
        }
        let Some(card) = state.representation.card_like() else {
            return false;
        };
        let mut costs = self
            .pack
            .spell_ability_definition_for_face(card.face.face)
            .map(|ability| ability.additional_costs.clone())
            .unwrap_or_default();
        // A paid buyback appends its parts to the ability's own (rule 702.27a).
        if spell.choices.buyback_paid
            && let Some(buyback) = self
                .pack
                .catalog()
                .face(card.face.face)
                .and_then(|face| face.buyback.as_ref())
        {
            costs.extend_from_slice(&buyback.additional_costs);
        }
        if spell.choices.surged.is_paid() {
            let Some(alternative) = card
                .card_definition()
                .and_then(|definition| crate::game::surge::ability_of(&self.pack, definition))
            else {
                return false;
            };
            costs.extend_from_slice(&alternative.additional_costs);
        }
        costs.extend_from_slice(crate::game::flashback::paid_parts(
            &self.pack,
            spell,
            card.face.face,
        ));
        costs.extend_from_slice(crate::game::play_permission::own_graveyard_costs(
            self,
            spell,
            card.face.face,
        ));
        // The announced X is part of the public announcement.
        if crate::game::additional_cost::discard_x::expand(&mut costs, &spell.choices).is_none()
            || crate::game::additional_cost::counted::expand(&mut costs, &spell.choices).is_none()
        {
            return false;
        }
        let selected = &spell.choices.ordered_objects;
        if spell
            .cost
            .additional_object_cost_group_count(ActivationSourceDisposition::None)
            != Some(costs.len())
        {
            return false;
        }
        let Some(from_hand) = hand_slots(&costs) else {
            return false;
        };
        from_hand.len() == selected.len()
            && selected.iter().enumerate().any(|(index, reference)| {
                from_hand[index]
                    && *reference == ObjectReference::LastKnown(id)
                    && !selected[..index].contains(reference)
            })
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
                                [AdditionalCostDefinition::ExileCardFromHand {
                                    color: Some(color),
                                    ..
                                }] if snapshot.characteristics.colors.contains(*color)
                            )
                    })
        };
        let query = self.rules_query();
        self.stack_objects()
            .iter()
            .copied()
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
                        || self.paid_permission_discard(state, spell, id)
                        || crate::game::blitz_recipient::paid_discard(self, state) == Some(id)
                        || crate::game::escalate_recipient::paid_discard(self, state, id)
                        || crate::game::replicate::paid_discard(self, state, id));
            }
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            ability.kind == StackAbilityKind::Activated
                && ability.controller == snapshot.effective_owner
                && self.paid_discard_selection(ability, id)
                && ability.activation_cost.as_ref().is_some_and(|cost| {
                    cost.has_single_additional_object_cost()
                        || self.pack.catalog().ability(ability.definition).is_some_and(
                            |definition| {
                                definition.activation.as_ref().is_some_and(|activation| {
                                    cost.additional_object_cost_group_count(
                                        activation.source_disposition,
                                    ) == Some(definition.additional_costs.len())
                                })
                            },
                        )
                })
        };
        self.stack_objects()
            .iter()
            .copied()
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

    /// A permission for a card can ask for discards in addition to the mana
    /// cost or in its place. When the spell paid more costs than it prints and
    /// each object it selected is one paid cost, a hand card among them was
    /// discarded or shown, and every player saw it (rule 404.2).
    fn paid_permission_discard(
        &self,
        state: &ObjectState,
        spell: &SpellState,
        id: LastKnownId,
    ) -> bool {
        let selected = &spell.choices.ordered_objects;
        spell.cast_via != CastMethod::Copy
            // A cost that the print does not name was added to the cast.
            && state.representation.card_like().is_some_and(|card| {
                self.pack
                    .spell_ability_definition_for_face(card.face.face)
                    .is_none_or(|printed| printed.additional_costs.len() < selected.len())
            })
            && spell
                .cost
                .additional_object_cost_group_count(ActivationSourceDisposition::None)
                == Some(selected.len())
            && selected.contains(&ObjectReference::LastKnown(id))
    }

    fn paid_spell_discard_selection(
        &self,
        state: &ObjectState,
        spell: &SpellState,
        id: LastKnownId,
    ) -> bool {
        let selected = &spell.choices.ordered_objects;
        let Some(definition) = state
            .representation
            .card_like()
            .and_then(|card| self.pack.spell_ability_definition_for_face(card.face.face))
        else {
            return false;
        };
        if spell.cast_via == CastMethod::Copy
            || spell
                .cost
                .additional_object_cost_group_count(ActivationSourceDisposition::None)
                != Some(selected.len())
        {
            return false;
        }
        // A single printed discard can precede other runtime object costs.
        if definition.additional_costs == [AdditionalCostDefinition::DiscardChosenCard] {
            let [ObjectReference::LastKnown(first), remaining @ ..] = selected.as_slice() else {
                return false;
            };
            return *first == id && !remaining.contains(&ObjectReference::LastKnown(id));
        }
        // Disclose each printed card only when the complete payment is the
        // distinct set of hand cards the spell's mandatory costs require.
        let mut seen = std::collections::BTreeSet::new();
        selected.len() == 2
            && selected.contains(&ObjectReference::LastKnown(id))
            && definition.additional_costs.len() == selected.len()
            && definition
                .additional_costs
                .iter()
                .all(|cost| *cost == AdditionalCostDefinition::DiscardChosenCard)
            && selected.iter().all(|reference| {
                let ObjectReference::LastKnown(retained) = reference else {
                    return false;
                };
                seen.insert(*retained)
                    && self
                        .printed_hand_snapshot(*retained)
                        .is_some_and(|snapshot| {
                            snapshot.effective_owner == spell.controller
                                && snapshot.game == self.state.active_game_id()
                        })
            })
    }

    fn paid_discard_selection(&self, ability: &StackAbilityState, id: LastKnownId) -> bool {
        let Some(definition) = self.pack.catalog().ability(ability.definition) else {
            return false;
        };
        let mut costs = definition.additional_costs.clone();
        if crate::game::additional_cost::counted::expand(&mut costs, &ability.choices).is_none() {
            return false;
        }
        if costs.len() > 1 {
            return self.paid_discard_list(ability, &costs, id);
        }
        let [cost] = costs.as_slice() else {
            return false;
        };
        let selected = &ability.choices.ordered_objects;
        match cost {
            // An exiled card is face up (rule 406.3), so it is as public as a
            // discarded one.
            AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::DiscardCard { .. }
            | AdditionalCostDefinition::ExileCardFromHand { count: 1, .. } => {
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
            // A discarded card is public in its owner's graveyard (rule 404.2).
            AdditionalCostDefinition::Alternatives { .. }
            | AdditionalCostDefinition::DiscardMatching { .. } => {
                let count = if let AdditionalCostDefinition::DiscardMatching { count, .. } = cost {
                    usize::from(*count)
                } else {
                    1
                };
                count > 0
                    && selected.len() == count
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
            | AdditionalCostDefinition::RevealCardsFromHand { .. }
            | AdditionalCostDefinition::SacrificeGrantingObject
            | AdditionalCostDefinition::UnattachGrantingObject
            | AdditionalCostDefinition::TapGrantingObject
            | AdditionalCostDefinition::ExileGrantingObject
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
            | AdditionalCostDefinition::SacrificePermanents { .. }
            | AdditionalCostDefinition::SacrificeAnyNumber(_)
            | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
            | AdditionalCostDefinition::SacrificeTokenSubtype(_)
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::PutSourceCounters { .. }
            | AdditionalCostDefinition::RemoveSourceCounters { .. }
            | AdditionalCostDefinition::RemoveCounters { .. }
            | AdditionalCostDefinition::RemoveCountersExact { .. }
            | AdditionalCostDefinition::RemoveAnyCounters { .. }
            | AdditionalCostDefinition::Blight(_)
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::BlightX
            | AdditionalCostDefinition::DiscardXCards(_)
            | AdditionalCostDefinition::Counted { .. }
            | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
            | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
            | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
            | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
            | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
            | AdditionalCostDefinition::TapPermanent(_)
            | AdditionalCostDefinition::TapPermanentCount { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
            | AdditionalCostDefinition::DiscardHand
            | AdditionalCostDefinition::MoveLibraryTop { .. }
            // The library hides the card that was put there (rule 401.2).
            | AdditionalCostDefinition::PutHandCardOnLibraryTop
            | AdditionalCostDefinition::PayPlayerCounters { .. }
            | AdditionalCostDefinition::PayLife(_) => false,
        }
    }
}

impl MagicEngine {
    /// Disclose a card of a several-component cost only when the complete
    /// payment fills every slot with a distinct object and the card fills a
    /// slot that takes from the activator's hand.
    fn paid_discard_list(
        &self,
        ability: &StackAbilityState,
        costs: &[AdditionalCostDefinition],
        id: LastKnownId,
    ) -> bool {
        let selected = &ability.choices.ordered_objects;
        let Some(from_hand) = hand_slots(costs) else {
            return false;
        };
        from_hand.len() == selected.len()
            && selected.iter().enumerate().all(|(index, reference)| {
                !selected[..index].contains(reference)
                    && (!from_hand[index]
                        || matches!(reference, ObjectReference::LastKnown(retained)
                        if self.printed_hand_snapshot(*retained).is_some_and(|snapshot| {
                            snapshot.effective_owner == ability.controller
                                && snapshot.game == self.state.active_game_id()
                        })))
            })
            && selected.iter().enumerate().any(|(index, reference)| {
                from_hand[index] && *reference == ObjectReference::LastKnown(id)
            })
    }
}

/// For each object slot of a printed cost list, whether its card comes from
/// hand. `None` when a component has no fixed slot count here.
fn hand_slots(costs: &[AdditionalCostDefinition]) -> Option<Vec<bool>> {
    let mut slots = Vec::new();
    for cost in costs {
        let (count, from_hand) = match cost {
            // Of an alternative, only a chosen card has a hand capture to
            // disclose.
            AdditionalCostDefinition::DiscardChosenCard
            | AdditionalCostDefinition::DiscardCard { .. }
            | AdditionalCostDefinition::Alternatives {
                discard: Some(_), ..
            }
            // A beheld card that is exiled arrives in a public zone (rule
            // 701.4a).
            | AdditionalCostDefinition::Behold { exiled: true, .. } => (1, true),
            AdditionalCostDefinition::ExileCardFromHand { count, .. }
            | AdditionalCostDefinition::DiscardPermanentsOfType { count, .. }
            | AdditionalCostDefinition::DiscardMatching { count, .. } => {
                (usize::from(*count), true)
            }
            // The cards stay in the hand, so the cost keeps no object.
            AdditionalCostDefinition::RevealCardsFromHand { .. }
            | AdditionalCostDefinition::PayLife(_)
            | AdditionalCostDefinition::PayPlayerCounters { .. }
            | AdditionalCostDefinition::DiscardRandomCards(_)
            | AdditionalCostDefinition::ExertSource
            | AdditionalCostDefinition::PutSourceCounters { .. }
            | AdditionalCostDefinition::ForecastReveal { .. }
            | AdditionalCostDefinition::PutHandCardOnLibraryTop
            | AdditionalCostDefinition::MoveLibraryTop { .. }
            | AdditionalCostDefinition::SacrificeGrantingObject
            | AdditionalCostDefinition::UnattachGrantingObject
            | AdditionalCostDefinition::TapGrantingObject
            | AdditionalCostDefinition::ExileGrantingObject => (0, false),
            AdditionalCostDefinition::SacrificePermanent(_)
            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
            | AdditionalCostDefinition::SacrificeTokenSubtype(_)
            | AdditionalCostDefinition::SacrificeAttachedCreature
            | AdditionalCostDefinition::ExilePermanent(_)
            | AdditionalCostDefinition::TapPermanent(_)
            | AdditionalCostDefinition::Blight(_)
            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
            | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
            | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
            | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. } => (1, false),
            AdditionalCostDefinition::SacrificePermanents { count, .. }
            | AdditionalCostDefinition::TapPermanentCount { count, .. }
            | AdditionalCostDefinition::ExileCardsFromYourGraveyard { count, .. }
            | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { count, .. } => {
                (usize::from(*count), false)
            }
            AdditionalCostDefinition::ReturnPermanentsToHand {
                count: vizier_content_magic::NumberExpr::Constant(count),
                ..
            } => (usize::try_from(*count).ok()?, false),
            AdditionalCostDefinition::Flash(_)
            | AdditionalCostDefinition::Waterbend(_)
            | AdditionalCostDefinition::Behold { exiled: false, .. }
            | AdditionalCostDefinition::CraftMaterials(_)
            | AdditionalCostDefinition::ReturnUnblockedAttacker
            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
            | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
            | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
            | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
            | AdditionalCostDefinition::Alternatives { discard: None, .. }
            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
            | AdditionalCostDefinition::SacrificeAnyNumber(_)
            | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
            | AdditionalCostDefinition::TapAttachedPermanent
            | AdditionalCostDefinition::RemoveSourceCounters { .. }
            | AdditionalCostDefinition::RemoveCounters { .. }
            | AdditionalCostDefinition::RemoveCountersExact { .. }
            | AdditionalCostDefinition::RemoveAnyCounters { .. }
            | AdditionalCostDefinition::CollectEvidence(_)
            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
            | AdditionalCostDefinition::Counted { .. }
            | AdditionalCostDefinition::BlightX
            | AdditionalCostDefinition::DiscardXCards(_)
            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
            | AdditionalCostDefinition::UntapPermanentCount { .. }
            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
            | AdditionalCostDefinition::DiscardLastCardDrawnThisTurn
            | AdditionalCostDefinition::GainLife { .. }
            | AdditionalCostDefinition::EachOtherPlayerGainsLife(_)
            | AdditionalCostDefinition::DiscardHand => return None,
        };
        slots.extend(std::iter::repeat_n(from_hand, count));
    }
    Some(slots)
}

#[cfg(test)]
#[path = "projection_discard_cost_tests.rs"]
mod tests;

#[cfg(test)]
mod colored_graveyard_cost_tests {
    use super::*;
    use vizier_content_magic::ManaColor;

    #[test]
    fn colored_graveyard_slots_do_not_disclose_hand_cards() {
        let cost = AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
            count: 3,
            color: ManaColor::Black,
            exclude_source: false,
        };
        assert_eq!(
            hand_slots(std::slice::from_ref(&cost)),
            Some(vec![false; 3])
        );
        assert_eq!(
            hand_slots(&[cost, AdditionalCostDefinition::DiscardChosenCard]),
            Some(vec![false, false, false, true])
        );
    }
}
