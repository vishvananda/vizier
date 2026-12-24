//! A card name chosen as a permanent enters (CR 201.3 and 607.2d). The domain
//! is every card name, so the question lists no candidate and the engine
//! checks the named answer.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{CardNameId, NameRestriction, PermanentType, RegionCardType};
use vizier_core::PlayerId;

use crate::game::in_flight::InFlightAction;
use crate::game::{MagicEngine, MagicOutcome, PendingValueDecision};

pub(super) fn pending(in_flight: &InFlightAction, authority: PlayerId) -> MagicOutcome {
    MagicOutcome::SuspendedValueChoice(decision(in_flight, authority))
}

/// The pending decision. No candidate stands for every card name.
pub(in crate::game) fn decision(
    in_flight: &InFlightAction,
    authority: PlayerId,
) -> PendingValueDecision {
    PendingValueDecision {
        id: in_flight.decision,
        player: in_flight.decision_player,
        authority,
        source: in_flight.subject.object(),
        expected_revision: in_flight.decision_revision,
        candidates: Vec::new(),
    }
}

/// Whether a card with this name satisfies the restriction. One scan of the
/// faces of the catalog for one named answer.
pub(super) fn admits(engine: &MagicEngine, name: CardNameId, restriction: NameRestriction) -> bool {
    let pack = &engine.pack;
    let catalog = pack.catalog();
    let [land, creature, artifact] = [
        PermanentType::Land,
        PermanentType::Creature,
        PermanentType::Artifact,
    ]
    .map(|kind| pack.region_card_type_id(RegionCardType::Permanent(kind)));
    let basic = catalog.registries.supertypes.id_for("Basic");
    catalog
        .faces
        .iter()
        .filter(|face| face.name == name)
        .any(|face| {
            let line = &face.type_line;
            let has = |id: Option<_>| id.is_some_and(|id| line.card_types.contains(&id));
            let is_basic = basic.is_some_and(|id| line.supertypes.contains(&id));
            match restriction {
                NameRestriction::Any => true,
                NameRestriction::Nonland => !has(land),
                NameRestriction::Creature => has(creature),
                NameRestriction::Land => has(land),
                NameRestriction::NoncreatureNonland => !has(creature) && !has(land),
                NameRestriction::NonartifactNonland => !has(artifact) && !has(land),
                NameRestriction::NotBasicLand => !(is_basic && has(land)),
                NameRestriction::NonbasicLand => has(land) && !is_basic,
            }
        })
}
