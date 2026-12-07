//! Game-scoped knowledge used to project visible card identities.

use crate::game::query::RulesQuery;
use crate::state::{CardSubstrate, KnowledgeMask};
use vizier_core::{ObjectId, PlayerId};

impl RulesQuery<'_> {
    pub(in crate::game) fn has_controlled_player_knowledge(
        &self,
        viewer: PlayerId,
        player: PlayerId,
    ) -> bool {
        self.player(viewer).is_some()
            && self.player(player).is_some()
            && self
                .active_game()
                .knowledge
                .viewers
                .get(&viewer)
                .is_some_and(|knowledge| {
                    knowledge.controlled_player_grants.iter().any(|grant| {
                        grant.player == player && self.duration_active(&grant.duration)
                    })
                })
    }

    pub(in crate::game) fn object_knowledge(
        &self,
        viewer: PlayerId,
        object: ObjectId,
    ) -> KnowledgeMask {
        let Some(state) = self.object(object) else {
            return KnowledgeMask(0);
        };
        let Some(knowledge) = self.active_game().knowledge.viewers.get(&viewer) else {
            return KnowledgeMask(0);
        };
        let mut facts = KnowledgeMask(0);
        for grant in &knowledge.object_grants {
            if grant.object == object && self.duration_active(&grant.duration) {
                facts.0 |= grant.facts.0;
            }
        }
        let components = state
            .representation
            .card_like()
            .and_then(|card| match &card.substrate {
                CardSubstrate::Components { components, .. } => Some(components.as_slice()),
                CardSubstrate::Token { .. }
                | CardSubstrate::Virtual { .. }
                | CardSubstrate::Opaque { .. } => None,
            })
            .unwrap_or_default();
        for grant in &knowledge.component_grants {
            if components.contains(&grant.component) && self.duration_active(&grant.duration) {
                facts.0 |= grant.facts.0;
            }
        }
        facts
    }
}
