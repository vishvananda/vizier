//! A mutation retains the permanent and transfers the spell's physical components.

use super::{
    CardLikeRepresentation, CardSubstrate, ComponentArrangement, EventApplyError, MagicState,
    ObjectRole, Representation, ZoneChangeBatch,
};
use std::sync::Arc;
use vizier_core::ObjectId;

fn parts(card: &CardLikeRepresentation) -> Vec<CardLikeRepresentation> {
    if card.copy.is_none()
        && let CardSubstrate::Components {
            arrangement: ComponentArrangement::Mutated { parts, .. },
            ..
        } = &card.substrate
    {
        return (**parts).clone();
    }
    vec![card.clone()]
}

pub(crate) fn merge(
    source: &CardLikeRepresentation,
    target: &CardLikeRepresentation,
    over: bool,
) -> Result<CardLikeRepresentation, EventApplyError> {
    let mut joined = parts(target);
    let incoming = parts(source);
    if over {
        joined.splice(0..0, incoming);
    } else {
        joined.extend(incoming);
    }
    let definition = joined
        .iter()
        .find_map(CardLikeRepresentation::card_definition)
        .ok_or(EventApplyError::Precondition)?;
    let components = joined
        .iter()
        .flat_map(CardLikeRepresentation::components)
        .copied()
        .collect();
    let mutations = match &target.substrate {
        CardSubstrate::Components {
            arrangement: ComponentArrangement::Mutated { mutations, .. },
            ..
        } => mutations
            .checked_add(1)
            .ok_or(EventApplyError::CursorOverflow)?,
        _ => 1,
    };
    let mut face = joined[0].face.clone();
    // Face-down is a status of the existing permanent, rather than of the incoming spell.
    face.face_down = target.face.face_down;
    let result = CardLikeRepresentation {
        substrate: CardSubstrate::Components {
            definition,
            components: Arc::new(components),
            arrangement: ComponentArrangement::Mutated {
                parts: Arc::new(joined),
                mutations,
            },
        },
        face,
        copy: None,
    };
    super::validate::validate_card_like(&result).map_err(EventApplyError::State)?;
    Ok(result)
}

pub(super) fn apply(
    state: &mut MagicState,
    target: ObjectId,
    over: bool,
    spell: &ZoneChangeBatch,
) -> Result<(), EventApplyError> {
    let [transition] = spell.transitions.as_slice() else {
        return Err(EventApplyError::Precondition);
    };
    if !transition.successors.is_empty() {
        return Err(EventApplyError::Precondition);
    }
    let source = state
        .objects()
        .get(transition.old_object)
        .ok_or(EventApplyError::UnknownObject)?;
    let destination = state
        .objects()
        .get(target)
        .ok_or(EventApplyError::UnknownObject)?;
    if source.game != destination.game
        || !matches!(source.role, ObjectRole::Spell(_))
        || !matches!(destination.role, ObjectRole::Permanent(_))
    {
        return Err(EventApplyError::WrongObjectRole);
    }
    let combined = merge(
        source
            .representation
            .card_like()
            .ok_or(EventApplyError::Precondition)?,
        destination
            .representation
            .card_like()
            .ok_or(EventApplyError::Precondition)?,
        over,
    )?;
    carry_spell_effects(state, transition.old_object, target);
    super::transition::apply_zone_change_batch_in_event(state, spell)
        .map_err(EventApplyError::Zone)?;
    for (_, game) in state.instances.iter_mut() {
        for player in game.players.values_mut() {
            player
                .outside_game
                .retain(|component| !combined.components().contains(component));
        }
    }
    for component in combined.components() {
        Arc::make_mut(&mut state.components)
            .get_mut(*component)
            .ok_or(EventApplyError::UnknownComponent)?
            .current_object = Some(target);
    }
    state
        .objects_mut()
        .get_mut(target)
        .ok_or(EventApplyError::UnknownObject)?
        .representation = Representation::CardLike(combined);
    Ok(())
}

fn carry_spell_effects(state: &mut MagicState, source: ObjectId, target: ObjectId) {
    use super::{AffectedSetPolicy, EffectKind, ObjectReference, TypedValue};
    state.effects_mut().for_each_mut(|_, effect| {
        let EffectKind::Continuous(continuous) = &mut effect.kind else {
            return;
        };
        let AffectedSetPolicy::LockedSpellToPermanent(objects) = &mut continuous.affected else {
            return;
        };
        if !objects.contains(&ObjectReference::Live(source)) {
            return;
        }
        for reference in objects {
            if *reference == ObjectReference::Live(source) {
                *reference = ObjectReference::Live(target);
            }
        }
        for capture in &mut effect.captured {
            if *capture == TypedValue::Object(ObjectReference::Live(source)) {
                *capture = TypedValue::Object(ObjectReference::Live(target));
            }
        }
    });
}

fn leaves(
    state: &MagicState,
    catalog: &vizier_content_magic::DefinitionCatalog,
    card: &CardLikeRepresentation,
) -> Result<Vec<CardLikeRepresentation>, super::ZoneChangeError> {
    if let Some(parts) = super::melded_components::parts(state, catalog, card)? {
        return Ok(parts);
    }
    match &card.substrate {
        CardSubstrate::Components {
            arrangement: ComponentArrangement::Mutated { parts, .. },
            ..
        } => {
            let mut result = Vec::new();
            for part in parts.iter() {
                result.extend(leaves(state, catalog, part)?);
            }
            Ok(result)
        }
        _ => Ok(vec![card.clone()]),
    }
}

/// How many objects these moves create beyond one for each moved object. A
/// merged or melded permanent leaves as each of its cards (rules 712.21 and
/// 730.3). A caller that names an object before the moves commit skips that
/// many free identities.
pub(crate) fn extra_departures(
    state: &MagicState,
    catalog: &vizier_content_magic::DefinitionCatalog,
    batches: &[Vec<super::ZoneChangeRequest>],
) -> Result<usize, super::ZoneChangeError> {
    let mut extra = 0;
    for change in batches.iter().flatten() {
        let card = state
            .objects()
            .get(change.object)
            .and_then(|object| object.representation.card_like());
        if let Some(card) = card {
            extra += leaves(state, catalog, card)?.len().saturating_sub(1);
        }
    }
    Ok(extra)
}

pub(super) fn split_departures(
    state: &MagicState,
    catalog: &vizier_content_magic::DefinitionCatalog,
    pending: &mut [(super::ZoneTransition, Vec<super::RegionPlacement>)],
) -> Result<(), super::ZoneChangeError> {
    let count = pending
        .iter()
        .map(|(transition, _)| {
            if transition.successors.len() != 1 {
                return Ok(0);
            }
            transition
                .last_known
                .object
                .representation
                .card_like()
                .map_or(Ok(0), |card| {
                    leaves(state, catalog, card).map(|parts| parts.len().saturating_sub(1))
                })
        })
        .collect::<Result<Vec<usize>, super::ZoneChangeError>>()?
        .into_iter()
        .sum();
    let mut ids = state
        .objects()
        .next_ids(count)
        .map_err(|_| super::ZoneChangeError::IdentityExhausted)?
        .into_iter();
    for (transition, placements) in pending {
        if transition.successors.len() != 1 {
            continue;
        }
        let Some(card) = transition.last_known.object.representation.card_like() else {
            continue;
        };
        let parts = leaves(state, catalog, card)?;
        if parts.len() < 2 {
            continue;
        }
        let prototype = transition.successors[0].clone();
        let placement = placements[0];
        transition.successors.clear();
        placements.clear();
        for (index, mut part) in parts.into_iter().enumerate() {
            part.copy = None;
            part.face.cast_method = None;
            part.face.face_down = None;
            part.face.orientation = super::FaceOrientation::Normal;
            if let Some(definition) = part.card_definition() {
                part.face.face = catalog
                    .card(definition)
                    .ok_or(super::ZoneChangeError::ComponentMismatch)?
                    .default_face;
            }
            let mut successor = prototype.clone();
            if index != 0 {
                successor.object.id = ids
                    .next()
                    .ok_or(super::ZoneChangeError::IdentityExhausted)?;
            }
            successor.component_lineage = part.components().to_vec();
            successor.object.representation = Representation::CardLike(part);
            transition.successors.push(successor);
            placements.push(placement);
        }
    }
    Ok(())
}
