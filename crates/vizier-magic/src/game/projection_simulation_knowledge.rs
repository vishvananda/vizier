//! Admission of the viewer's contributing knowledge semantics. Grant IDs,
//! hidden component IDs, sources and timestamps never leave this owner.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::{ObjectId, PlayerId};

use crate::game::MagicEngine;
use crate::state::{
    CardSubstrate, Duration, KnowledgeMask, RegionScope, RegionState, VisibilityPolicy, ZoneKind,
};

impl MagicEngine {
    pub(in crate::game) fn simulation_position_lifetime_supported(
        &self,
        viewer: PlayerId,
        object: ObjectId,
    ) -> bool {
        self.active_game()
            .knowledge
            .viewers
            .get(&viewer)
            .is_some_and(|knowledge| {
                knowledge.object_grants.iter().any(|grant| {
                    grant.object == object
                        && grant.facts.contains(KnowledgeMask::POSITION)
                        && grant.duration == Duration::Permanent
                })
            })
    }

    pub(in crate::game) fn simulation_knowledge_lifetime_supported(
        &self,
        viewer: PlayerId,
        object: ObjectId,
        region: &RegionState,
    ) -> bool {
        if !matches!(region.kind, ZoneKind::Hand | ZoneKind::Library) {
            return true;
        }
        let owner = match region.scope {
            RegionScope::Player(player) => Some(player),
            RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => None,
        };
        if region.kind == ZoneKind::Hand
            && owner == Some(viewer)
            && region.visibility == VisibilityPolicy::OwnerOnly
        {
            return true;
        }
        let query = self.rules_query();
        let Some(knowledge) = query.active_game().knowledge.viewers.get(&viewer) else {
            return false;
        };
        // Normal self-control is already reconstructed by production setup.
        // Persistent region visibility, foreign control-derived access and component
        // tracking would grant knowledge about future cards/incarnations. A
        // permanent object-identity grant cannot faithfully stand in for them.
        if (region.kind == ZoneKind::Library && region.visibility != VisibilityPolicy::Hidden)
            || (region.kind == ZoneKind::Hand && region.visibility != VisibilityPolicy::OwnerOnly)
            || owner.is_some_and(|owner| {
                owner != viewer && query.has_controlled_player_knowledge(viewer, owner)
            })
            || knowledge.region_grants.iter().any(|grant| {
                grant.region == region.id
                    && grant.container.is_none()
                    && grant.identity_epoch == region.identity_epoch
                    && grant.facts.contains(KnowledgeMask::DEFINITION)
                    && query.duration_active(&grant.duration)
            })
        {
            return false;
        }
        let components = query
            .object(object)
            .and_then(|state| state.representation.card_like())
            .and_then(|card| match &card.substrate {
                CardSubstrate::Components { components, .. } => Some(components.as_slice()),
                CardSubstrate::Token { .. }
                | CardSubstrate::Virtual { .. }
                | CardSubstrate::Opaque { .. } => None,
            })
            .unwrap_or_default();
        if knowledge.component_grants.iter().any(|grant| {
            components.contains(&grant.component)
                && grant.facts.contains(KnowledgeMask::DEFINITION)
                && query.duration_active(&grant.duration)
        }) {
            return false;
        }
        // A weaker duplicate grant changes no available knowledge or lifetime.
        // Prefer the permanent object identity, while still rejecting region or
        // component tracking above because those cover future incarnations.
        knowledge.object_grants.iter().any(|grant| {
            grant.object == object
                && grant.facts.contains(KnowledgeMask::DEFINITION)
                && grant.duration == Duration::Permanent
        })
    }
}

pub(super) fn context_supported(view: &crate::MagicView) -> bool {
    view.decision.is_none() && context_supported_with_targets(view)
}

pub(super) fn context_supported_with_targets(view: &crate::MagicView) -> bool {
    view.terminal.is_none()
        && view.turn.upcoming_players.is_empty()
        && view.players.iter().all(|player| !player.mana.unlimited)
        && view.variable.is_none()
        && view.mode.is_none()
        && view.object_choice.is_none()
        && view.tap_state.is_none()
        && view.basic_land_type.is_none()
        && view.text_word.is_none()
        && view.mana_ability.is_none()
        && view.damage_order.is_none()
        && view.replacement.is_none()
        && view.component.is_none()
        && view.trigger_order.is_none()
        && view.discard_placement.is_none()
}
