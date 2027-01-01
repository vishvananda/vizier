//! Rules 314.2 and 904.4: a scheme deck stays in the command zone. It is a
//! hidden, ordered region of that zone which one player owns. A game without
//! such a deck has no such region.

use super::{
    GameInstanceId, GameInstanceState, MagicState, ObjectRole, ObjectState, RegionId, RegionOrder,
    RegionScope, VisibilityPolicy, ZoneKind,
};
use vizier_content_magic::{CardDefinition, DefinitionCatalog, Layout};
use vizier_core::{ArenaError, ObjectId, PlayerId};

/// Whether the region is a deck of the command zone. Its cards are face down,
/// so none of their abilities function and no effect describes them.
pub fn is_variant_deck(region: &super::RegionState) -> bool {
    region.kind == ZoneKind::Command && matches!(region.scope, RegionScope::Player(_))
}

/// Whether cards of the command zone can state rules in this game: a scheme
/// or planar deck, or a conspiracy (rules 311.4, 314.5 and 315.5). A proof
/// that reads the battlefield alone does not hold in such a game. A face-down
/// conspiracy counts, because its owner can turn it up at any time. The work
/// is linear in the shared command zone.
pub(super) fn command_zone_states_rules(
    state: &MagicState,
    game: GameInstanceId,
    catalog: &DefinitionCatalog,
) -> bool {
    let Some(regions) = state.instances.get(game).map(|instance| &instance.regions) else {
        return false;
    };
    regions.values().iter().any(|region| {
        is_variant_deck(region)
            || (region.kind == ZoneKind::Command
                && region.scope == RegionScope::Shared
                && region
                    .loose_objects
                    .iter()
                    .filter_map(|id| state.objects().get(*id))
                    .any(|object| is_conspiracy_object(catalog, object)))
    })
}

fn is_conspiracy_object(catalog: &DefinitionCatalog, object: &ObjectState) -> bool {
    matches!(object.role, ObjectRole::ZoneCard)
        && object
            .representation
            .card_like()
            .and_then(super::entity::CardLikeRepresentation::card_definition)
            .and_then(|definition| catalog.card(definition))
            .is_some_and(|card| is_conspiracy(catalog, card))
}

impl GameInstanceState {
    /// The command region that all players share, which holds the face-up
    /// schemes, planes and conspiracies.
    pub(super) fn shared_command_region(&self) -> Option<RegionId> {
        self.regions.iter().find_map(|(id, region)| {
            (region.kind == ZoneKind::Command && region.scope == RegionScope::Shared).then_some(id)
        })
    }

    /// The deck of `player` in the command zone, if the player has one.
    #[must_use]
    pub fn variant_deck(&self, player: PlayerId) -> Option<RegionId> {
        self.regions.iter().find_map(|(id, region)| {
            (region.kind == ZoneKind::Command && region.scope == RegionScope::Player(player))
                .then_some(id)
        })
    }

    /// Gives `player` an empty deck in the command zone, top at the end. A
    /// second call returns the same deck.
    ///
    /// # Errors
    ///
    /// Returns an arena error when the region cannot be allocated.
    pub fn add_variant_deck(&mut self, player: PlayerId) -> Result<RegionId, ArenaError> {
        if let Some(deck) = self.variant_deck(player) {
            return Ok(deck);
        }
        let configuration = super::RegionConfiguration {
            kind: ZoneKind::Command,
            scope: RegionScope::Player(player),
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::Hidden,
        };
        self.regions
            .insert_with(|id| configuration.empty_region(id))
    }
}

/// Rules 311.5 and 901.6: the player of the current turn, or the next player in
/// turn order when that player has left the game. The work is linear in the
/// players.
pub fn planar_controller(
    state: &MagicState,
    game: GameInstanceId,
    turn_player: PlayerId,
) -> Option<PlayerId> {
    crate::primitives::departure_priority_recipient(state, game, turn_player)
}

/// Whether the card is a conspiracy (rule 315), by the type of its face.
pub fn is_conspiracy(catalog: &DefinitionCatalog, card: &CardDefinition) -> bool {
    catalog
        .registries
        .card_types
        .id_for("Conspiracy")
        .is_some_and(|kind| {
            card.faces
                .first()
                .and_then(|face| catalog.face(*face))
                .is_some_and(|face| face.type_line.card_types.contains(&kind))
        })
}

/// Whether `object` is a face-up scheme, plane or conspiracy card: a card of
/// one of those kinds in the shared command region.
pub fn is_face_up(state: &MagicState, catalog: &DefinitionCatalog, object: &ObjectState) -> bool {
    // Rule 315.5b: a face-down conspiracy has no abilities.
    matches!(object.role, ObjectRole::ZoneCard)
        && !super::agenda::is_hidden(object)
        && state
            .instances
            .get(object.game)
            .and_then(|instance| instance.regions.get(object.location.region))
            .is_some_and(|region| {
                region.kind == ZoneKind::Command && region.scope == RegionScope::Shared
            })
        && object
            .representation
            .card_like()
            .and_then(super::entity::CardLikeRepresentation::card_definition)
            .and_then(|definition| catalog.card(definition))
            .is_some_and(|card| {
                matches!(card.layout, Layout::Scheme | Layout::Planar)
                    || is_conspiracy(catalog, card)
            })
}

/// The controller of `object` when it is a face-up scheme or conspiracy card,
/// which is its owner (rules 314.5 and 315.6), or a face-up plane card, which
/// is the planar controller (rule 311.5). `None` for every other object.
pub fn face_up_controller(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object_id: ObjectId,
) -> Option<PlayerId> {
    let object = state.objects().get(object_id)?;
    if !is_face_up(state, catalog, object) {
        return None;
    }
    let definition = object.representation.card_like()?.card_definition()?;
    if catalog.card(definition)?.layout != Layout::Planar {
        return crate::state::characteristics::card_owner(state, object_id);
    }
    // The turn and the players decide the answer: it is not a property of
    // the card alone.
    super::characteristics::note_board_read();
    let flow = state.active_or_enclosing_flow(object.game)?;
    planar_controller(state, object.game, flow.flow().turn.player.id())
}
