//! Cost movement may return a previously visible card without sampling a face.
use crate::MagicEngine;
use crate::state::{CardComponentId, ZoneKind};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

pub(super) struct HiddenFence {
    visible_hands: BTreeSet<PlayerId>,
    hands: BTreeMap<PlayerId, Vec<ObjectId>>,
    libraries: BTreeMap<PlayerId, Vec<ObjectId>>,
    known_cards: BTreeSet<(Vec<CardComponentId>, CardDefId)>,
    announced_cast: Option<crate::game::cost_query_regions::library_cast::AnnouncedLibraryCast>,
    /// The library that stays when the cost takes cards from the top.
    paid_library: Option<(PlayerId, Vec<ObjectId>)>,
}

impl HiddenFence {
    pub(super) fn new(engine: &MagicEngine, viewer: PlayerId) -> Self {
        let zones = |kind| {
            engine
                .participating_players()
                .into_iter()
                .map(|player| {
                    (
                        player,
                        engine
                            .objects_in(engine.location(kind, Some(player)))
                            .to_vec(),
                    )
                })
                .collect()
        };
        // Use production disclosure before the payment. A card learned only
        // after a sampled draw cannot enter this set retroactively.
        let mut known_cards = engine
            .state
            .objects()
            .iter()
            .filter_map(|(object, state)| {
                let definition = engine.recipient_definition(viewer, object)?;
                let components = state.representation.card_like()?.components();
                (!components.is_empty()).then(|| (components.to_vec(), definition))
            })
            .collect::<BTreeSet<_>>();
        // A declared companion is public before payment, even while it has
        // no game object. Its exact physical card can therefore enter hand.
        for (_, effect) in engine.state.effects().iter() {
            if let Some(component) =
                crate::game::companion::validated_component(engine.rules_query(), effect)
                && let Some(definition) = engine.component_definition(component)
            {
                known_cards.insert((vec![component], definition));
            }
        }
        Self {
            visible_hands: engine
                .participating_players()
                .into_iter()
                .filter(|player| engine.viewer_controls_player(viewer, *player))
                .collect(),
            hands: zones(ZoneKind::Hand),
            libraries: zones(ZoneKind::Library),
            known_cards,
            announced_cast: crate::game::cost_query_regions::library_cast::announced(
                engine, viewer,
            ),
            paid_library: crate::game::additional_cost::library_top::library_after_cost(engine),
        }
    }

    pub(super) fn unchanged(&self, engine: &MagicEngine) -> bool {
        self.libraries.iter().all(|(player, cards)| {
            let after = engine.objects_in(engine.location(ZoneKind::Library, Some(*player)));
            after == cards
                // A cost can put a card from the hand on top of its owner's
                // library. The payer knew the card before the payment.
                || (self.visible_hands.contains(player)
                    && after.starts_with(cards)
                    && after[cards.len()..]
                        .iter()
                        .all(|card| self.known_return(engine, *card)))
                || self
                    .paid_library
                    .as_ref()
                    .is_some_and(|(payer, kept)| payer == player && kept.as_slice() == after)
                || self.announced_cast.as_ref().is_some_and(|cast| {
                    cast.owner == *player && cast.permits_library(cards, after, engine)
                })
        }) && self.hands.iter().all(|(player, cards)| {
            let after = engine.objects_in(engine.location(ZoneKind::Hand, Some(*player)));
            if self.visible_hands.contains(player) {
                after
                    .iter()
                    .all(|card| cards.contains(card) || self.known_return(engine, *card))
            } else {
                // A public object returned as a cost can enter its owner's
                // hidden hand. Preserve every previously hidden occurrence and
                // permit only additions whose exact components were known
                // before payment; a sampled draw cannot acquire that grant.
                after
                    .iter()
                    .filter(|card| cards.contains(card))
                    .copied()
                    .collect::<Vec<_>>()
                    == *cards
                    && after
                        .iter()
                        .all(|card| cards.contains(card) || self.known_return(engine, *card))
            }
        })
    }

    fn known_return(&self, engine: &MagicEngine, object: ObjectId) -> bool {
        engine
            .state
            .objects()
            .get(object)
            .and_then(|state| state.representation.card_like())
            .is_some_and(|card| {
                !card.components().is_empty()
                    && card.card_definition().is_some_and(|definition| {
                        self.known_cards
                            .contains(&(card.components().to_vec(), definition))
                    })
            })
    }
}

#[cfg(test)]
#[path = "recipient_payment_hidden_fence_tests.rs"]
mod tests;
