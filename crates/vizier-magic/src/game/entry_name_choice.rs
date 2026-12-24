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
pub(in crate::game) fn admits(
    engine: &MagicEngine,
    name: CardNameId,
    restriction: NameRestriction,
) -> bool {
    admitted(engine, restriction).any(|admitted| admitted == name)
}

/// The names that the restriction admits, each once and in the order of their
/// ids. One scan of the faces and one of the name registry, so the work is
/// linear in the faces and the names.
pub(in crate::game) fn names_within(
    engine: &MagicEngine,
    restriction: NameRestriction,
) -> Vec<CardNameId> {
    let count = engine.pack.catalog().registries.card_names.entries().len();
    let mut passes = vec![false; count];
    for name in admitted(engine, restriction) {
        if let Some(pass) = passes.get_mut(name.index() as usize) {
            *pass = true;
        }
    }
    (0..)
        .zip(passes)
        .filter(|(_, pass)| *pass)
        .map(|(index, _)| CardNameId::from_index(index))
        .collect()
}

/// The name of each face that satisfies the restriction, in face order. One
/// scan of the faces of the catalog.
fn admitted(
    engine: &MagicEngine,
    restriction: NameRestriction,
) -> impl Iterator<Item = CardNameId> + '_ {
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
        .filter(move |face| {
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
        .map(|face| face.name)
}
