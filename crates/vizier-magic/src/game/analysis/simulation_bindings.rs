//! Hypothesis-local descendant handles from an already permitted projection.
//!
//! Frozen root bindings remain authoritative for root action identity. New
//! handles are private to this hypothetical descendant: they are never accepted
//! as live root actions. Sorting uses visible typed facts, never lineage or IDs,
//! and breaks a tie between permanents by when each entered the battlefield,
//! which is public and which the transposition key keeps as an order: two
//! positions under one key then issue each handle to the same card.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;

use crate::{AnalysisIdentity, MagicView, VisiblePermanentDefinition};

use super::SimulationError;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Location {
    Battlefield,
    Zone(crate::state::ZoneKind, Option<PlayerId>),
    Stack(usize),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Facts {
    location: Location,
    identity: AnalysisIdentity,
    owner: PlayerId,
    controller: PlayerId,
    tapped: bool,
    damage: i64,
    power: Option<i64>,
    toughness: Option<i64>,
}

pub(super) fn visible_cards(
    view: &MagicView,
    arrival: impl Fn(u64) -> u64,
) -> Result<Vec<u64>, SimulationError> {
    visible_cards_for(view, false, arrival)
}

/// Native identity binding can retain public tokens without declaring them to be
/// inventory cards. This does not authorize an executable root or a V8 action.
pub(super) fn semantic_visible_cards(
    view: &MagicView,
    arrival: impl Fn(u64) -> u64,
) -> Result<Vec<u64>, SimulationError> {
    let mut visible = visible_cards_for(view, true, arrival)?;
    // A blind library cast is an issued source occurrence, without a visible
    // definition. Its graph owner binds only that current top position.
    for offer in &view.actions {
        if (offer.kind == crate::VisibleActionKind::CastSpell
            || offer.kind == crate::VisibleActionKind::PlayBackFace)
            && let Some(source) = offer.source
            && !visible.contains(&source)
        {
            visible.push(source);
        }
    }
    Ok(visible)
}

/// A public zone exposes an opaque card's position and count even when the
/// legacy UI has no definition-bearing `VisibleCard` for it. Issue its handle
/// in the same projection, but never add it to the visible-card list.
/// When the permanent a projection handle names entered the battlefield,
/// for ordering permanents a player sees as the same; zero for anything
/// else.
pub(super) fn arrival<'a>(
    engine: &'a crate::MagicEngine,
    projection: &'a crate::ViewerProjection,
) -> impl Fn(u64) -> u64 + 'a {
    move |handle| {
        projection
            .resolve(handle)
            .and_then(|object| engine.state.objects().get(object))
            .and_then(|object| match &object.role {
                crate::state::ObjectRole::Permanent(permanent) => {
                    Some(permanent.battlefield_timestamp.0)
                }
                crate::state::ObjectRole::ZoneCard
                | crate::state::ObjectRole::Spell(_)
                | crate::state::ObjectRole::StackAbility(_)
                | crate::state::ObjectRole::InherentAbility(_)
                | crate::state::ObjectRole::Emblem { .. } => None,
            })
            .unwrap_or(0)
    }
}

fn visible_cards_for(
    view: &MagicView,
    semantic: bool,
    arrival: impl Fn(u64) -> u64,
) -> Result<Vec<u64>, SimulationError> {
    let mut cards = Vec::new();
    for card in &view.battlefield {
        let identity = match card.definition {
            VisiblePermanentDefinition::Card(definition) => AnalysisIdentity::Card(definition),
            // A token's definition is a public typed fact, the same class of
            // thing as a printed card's, so it sorts a handle as well as one
            // does. The semantic path has always said so; the search path
            // refused, which cost it every board holding a token rather than
            // costing it the token.
            VisiblePermanentDefinition::Token(definition) => AnalysisIdentity::Token(definition),
            // Bind the visible occurrence without inventing its hidden card
            // identity. Export still has to construct an opaque row for it.
            VisiblePermanentDefinition::FaceDown if semantic => AnalysisIdentity::Unknown,
            VisiblePermanentDefinition::FaceDown => {
                return Err(SimulationError::UnsupportedProfile);
            }
        };
        cards.push((
            Facts {
                location: Location::Battlefield,
                identity,
                owner: card.owner,
                controller: card.controller,
                tapped: card.tapped,
                damage: card.damage,
                power: card.power,
                toughness: card.toughness,
            },
            card.handle,
        ));
    }
    for zone in &view.zones {
        for card in &zone.cards {
            cards.push((
                Facts {
                    location: Location::Zone(zone.kind, zone.owner),
                    identity: AnalysisIdentity::Card(card.definition),
                    owner: card.owner,
                    controller: card.owner,
                    tapped: false,
                    damage: 0,
                    power: None,
                    toughness: None,
                },
                card.handle,
            ));
        }
    }
    for (index, card) in view.stack.iter().enumerate() {
        cards.push((
            Facts {
                location: Location::Stack(index),
                identity: match card.definition.or(card.source_definition) {
                    Some(definition) => AnalysisIdentity::Card(definition),
                    // Stack order supplies occurrence identity. A missing printed
                    // card (e.g. a token's ability) is not a made-up definition.
                    None if semantic => AnalysisIdentity::Unknown,
                    None => return Err(SimulationError::UnsupportedProfile),
                },
                owner: card.owner,
                controller: card.controller,
                tapped: false,
                damage: 0,
                power: None,
                toughness: None,
            },
            card.handle,
        ));
    }
    // Arrival first, then the facts with a stable sort: permanents a player
    // sees as the same keep the order they entered in.
    cards.sort_by_cached_key(|(facts, handle)| {
        matches!(facts.location, Location::Battlefield).then(|| arrival(*handle))
    });
    cards.sort_by(|left, right| left.0.cmp(&right.0));
    let mut visible = cards
        .into_iter()
        .map(|(_, handle)| handle)
        .collect::<Vec<_>>();
    // A source-choice decision may name a departed incarnation that has no
    // current card row. Bind the already-issued choice identity; the graph
    // still admits its facts only through the permitted retained snapshot.
    for handle in view
        .object_choice
        .iter()
        .flat_map(|choice| &choice.candidates)
    {
        if !visible.contains(handle) {
            visible.push(*handle);
        }
    }
    Ok(visible)
}
