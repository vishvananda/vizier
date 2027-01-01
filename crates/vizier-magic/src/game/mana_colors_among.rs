//! "One mana of any color among ...": the colors of the objects that a
//! mana ability's predicate accepts narrow its choice (CR 106.7). One pass
//! over one zone, the battlefield or the controller's graveyard, or over the
//! cards that the source exiled, for each read. A commander color identity
//! takes one pass over the card components of the game.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::query::RulesQuery;
use crate::state::{ManaKind, ObjectReference, ZoneKind};
use vizier_content_magic::{ManaColor, TargetObjectDomain, TargetPredicate};
use vizier_core::ObjectId;

/// The kinds of `offered` that are a color among the objects. A colorless
/// object gives no kind, because colorless is not a color (CR 105.4).
pub(super) fn narrow(
    query: RulesQuery<'_>,
    source: ObjectId,
    predicate: &TargetPredicate,
    offered: Vec<ManaKind>,
) -> Vec<ManaKind> {
    let Some(controller) = query.mana_source_player(source) else {
        return Vec::new();
    };
    narrow_for(query, controller, source, predicate, offered)
}

pub(super) fn narrow_for(
    query: RulesQuery<'_>,
    controller: vizier_core::PlayerId,
    source: ObjectId,
    predicate: &TargetPredicate,
    offered: Vec<ManaKind>,
) -> Vec<ManaKind> {
    let TargetPredicate::ObjectMatching {
        domain,
        predicate,
        inputs,
    } = predicate
    else {
        return Vec::new();
    };
    let reference = ObjectReference::Live(source);
    let substitutions = super::text_words::substitutions(query, &reference);
    let zone = |kind, player| query.objects_in(query.location(kind, player)).to_vec();
    let candidates = match domain {
        TargetObjectDomain::Permanent => zone(ZoneKind::Battlefield, None),
        TargetObjectDomain::ControllerGraveyard => zone(ZoneKind::Graveyard, Some(controller)),
        TargetObjectDomain::ExiledWithSource => {
            super::evaluator::RuntimeQueries::cards_exiled_with(&query, &reference)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|card| match card {
                    ObjectReference::Live(card) => Some(card),
                    ObjectReference::LastKnown(_) => None,
                })
                .collect()
        }
        // No compiled ability names these, so they give no color.
        TargetObjectDomain::Graveyard
        | TargetObjectDomain::Spell
        | TargetObjectDomain::SpellOrPermanent
        | TargetObjectDomain::PermanentOrPlayer
        | TargetObjectDomain::PermanentOrOpponent
        | TargetObjectDomain::AnyPermanentOrPlayer
        | TargetObjectDomain::AnyPermanentOrOpponent
        | TargetObjectDomain::Exile => return Vec::new(),
        TargetObjectDomain::CommanderIdentity => return in_identity(query, controller, offered),
    };
    let matching = candidates
        .into_iter()
        .filter(|object| {
            super::query::target_object_matches(
                query,
                controller,
                Some(&reference),
                *object,
                (*domain, predicate, inputs),
                &substitutions,
            )
        })
        .map(ObjectReference::Live)
        .collect::<Vec<_>>();
    offered
        .into_iter()
        .filter(|kind| {
            color(*kind).is_some_and(|color| {
                matching.iter().any(|object| {
                    super::evaluator::RuntimeQueries::object_has_color(&query, object, color)
                        == Some(true)
                })
            })
        })
        .collect()
}

/// The kinds of `offered` in the color identity of a card that `player`
/// designated as a commander (rule 903.4). Without one there is none.
pub(super) fn in_identity(
    query: RulesQuery<'_>,
    player: vizier_core::PlayerId,
    offered: Vec<ManaKind>,
) -> Vec<ManaKind> {
    let identities = query
        .magic_state()
        .components
        .values()
        .filter(|component| {
            component
                .designations
                .iter()
                .find_map(crate::state::commander::designating_player)
                == Some(player)
        })
        .filter_map(|component| query.pack.catalog().card(component.definition))
        .map(|card| card.color_identity)
        .collect::<Vec<_>>();
    offered
        .into_iter()
        .filter(|kind| {
            color(*kind).is_some_and(|color| identities.iter().any(|set| set.contains(color)))
        })
        .collect()
}

fn color(kind: ManaKind) -> Option<ManaColor> {
    match kind {
        ManaKind::White => Some(ManaColor::White),
        ManaKind::Blue => Some(ManaColor::Blue),
        ManaKind::Black => Some(ManaColor::Black),
        ManaKind::Red => Some(ManaColor::Red),
        ManaKind::Green => Some(ManaColor::Green),
        ManaKind::Colorless => None,
    }
}
