//! A publicly announced activation from hand reveals its source card,
//! without linking its former private hand identity to another incarnation.
use super::MagicEngine;
use crate::state::MagicCost as _;
use crate::state::{
    LastKnownId, LastKnownState, ObjectReference, ObjectRole, ObjectState, RegionScope,
    RulesSource, StackAbilityKind, VisibilityScope, ZoneKind,
};
use vizier_content_magic::AbilityZone;

impl MagicEngine {
    pub(in crate::game) fn public_discard_source_snapshot(&self, id: LastKnownId) -> bool {
        let query = self.rules_query();
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let announced = |state: &crate::state::ObjectState| {
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            ability.kind == StackAbilityKind::Activated
                && ability.source == ObjectReference::LastKnown(id)
                && ability.controller == snapshot.effective_owner
                && snapshot
                    .characteristics
                    .abilities
                    .contains(&ability.definition)
                && self
                    .pack
                    .catalog()
                    .ability(ability.definition)
                    .is_some_and(|definition| {
                        definition.active_zones.zones.contains(&AbilityZone::Hand)
                            && definition.activation.as_ref().is_some_and(|activation| {
                                activation.source_disposition.discards_source()
                            })
                    })
                && ability
                    .activation_cost
                    .as_ref()
                    .is_some_and(crate::state::LockedCost::discards_source)
        };
        self.stack_objects()
            .iter()
            .copied()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                let Some(state) = query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                else {
                    return false;
                };
                announced(state)
            })
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == VisibilityScope::Public
                    && announced(&announcement.object)
            })
    }

    /// A mana ability of a card in hand reveals the card and moves it from
    /// there as its cost (rules 602.2a and 605.3a). The mana that it made
    /// names the card, in a pool or in the payment of a spell or ability. The
    /// permanent that the spell became keeps that name (rule 400.7d).
    pub(in crate::game) fn public_hand_mana_source_snapshot(&self, id: LastKnownId) -> bool {
        let Some(snapshot) = self.printed_hand_snapshot(id) else {
            return false;
        };
        let moves_itself = snapshot.characteristics.abilities.iter().any(|ability| {
            self.pack
                .catalog()
                .ability(*ability)
                .is_some_and(|definition| {
                    definition.active_zones.zones.contains(&AbilityZone::Hand)
                        && definition.activation.as_ref().is_some_and(|activation| {
                            activation.is_mana_ability
                                && activation.source_disposition.leaves_battlefield()
                        })
                })
        });
        if !moves_itself {
            return false;
        }
        let reference = ObjectReference::LastKnown(id);
        let query = self.rules_query();
        if query
            .active_game()
            .players
            .values()
            .any(|player| player.mana.iter().any(|unit| unit.source == reference))
        {
            return true;
        }
        let source = RulesSource::Object(reference.clone());
        let paid = |state: &ObjectState| {
            let payment = match &state.role {
                ObjectRole::Spell(spell) => &spell.payment,
                ObjectRole::StackAbility(ability) => &ability.payment,
                ObjectRole::Permanent(_) => {
                    return crate::game::casting_mana::names_source(state, &reference);
                }
                ObjectRole::ZoneCard
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => return false,
            };
            payment.payments.iter().any(|entry| entry.source == source)
        };
        self.stack_objects()
            .iter()
            .copied()
            .chain(self.active_flow().stack.live_resolving())
            .any(|object| {
                query
                    .resolution_object(object)
                    .or_else(|| query.object(object))
                    .is_some_and(paid)
            })
            || self
                .objects_in(self.location(ZoneKind::Battlefield, None))
                .iter()
                .any(|object| query.object(*object).is_some_and(paid))
            || self.state.last_known.iter().any(|(_, announcement)| {
                announcement.game == snapshot.game
                    && announcement.visibility == VisibilityScope::Public
                    && paid(&announcement.object)
            })
    }

    pub(in crate::game) fn printed_hand_snapshot(
        &self,
        id: LastKnownId,
    ) -> Option<&LastKnownState> {
        let query = self.rules_query();
        let snapshot = query.last_known(id)?;
        let card = snapshot.object.representation.card_like()?;
        // This supported profile discloses printed card information. Modified
        // hidden rows need their own explicit disclosure, never a blanket grant.
        if !matches!(snapshot.object.role, ObjectRole::ZoneCard)
            || snapshot.object.location.container.is_some()
            || card.face.face_down.is_some()
            || card.copy.is_some()
            || !snapshot.object.counters.is_empty()
            // A card carries its perpetual record to the public zone.
            || snapshot
                .object
                .designations
                .iter()
                .any(|row| !crate::state::perpetual::is_record(row.kind))
            || !snapshot.relations.is_empty()
            || !query
                .active_game()
                .regions
                .get(snapshot.object.location.region)
                .is_some_and(|region| {
                    region.kind == ZoneKind::Hand
                        && region.scope == RegionScope::Player(snapshot.effective_owner)
                })
        {
            return None;
        }
        Some(snapshot)
    }
}
