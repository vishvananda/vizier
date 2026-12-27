use vizier_content_magic::{AbilityDefId, CardDefId};
use vizier_core::ObjectId;

use super::{EngineFault, MagicEngine};
use crate::state::{CopyState, ObjectRole, ObjectState};

pub(super) fn abilities_for_entry(
    engine: &MagicEngine,
    object: ObjectId,
    definition: CardDefId,
) -> Vec<AbilityDefId> {
    let face = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .map(|card| card.face.face);
    let mut abilities: Vec<_> = face
        .map_or_else(
            || engine.pack.abilities(definition),
            |face| engine.pack.abilities_of_face(face),
        )
        .into_iter()
        .map(|ability| ability.id)
        .collect();
    abilities.extend(gained(engine.state.objects().get(object)));
    abilities.extend(granted_on_the_stack(engine, object, &abilities));
    abilities
}

/// The entry abilities of the permanent spell `object`, with what the
/// battlefield gives the permanent that it becomes (rule 614.12). A face-down
/// spell has none of its own (rule 708.2a), but it can be given some.
pub(super) fn spell_entry_abilities(
    engine: &MagicEngine,
    object: ObjectId,
    definition: CardDefId,
    copy: Option<&CopyState>,
) -> Result<Vec<AbilityDefId>, EngineFault> {
    let own = if super::face_down_cast::is_face_down(engine, object) {
        granted_on_the_stack(engine, object, &[])
    } else {
        copy.map_or_else(
            || abilities_for_entry(engine, object, definition),
            |copy| copy.copiable.abilities.to_vec(),
        )
    };
    let Some(ObjectRole::Spell(spell)) =
        engine.state.objects().get(object).map(|state| &state.role)
    else {
        return Ok(own);
    };
    engine
        .rules_query()
        .entering_abilities(
            object,
            spell.controller,
            copy,
            None,
            std::borrow::Cow::Owned(own),
        )
        .map(std::borrow::Cow::into_owned)
}

/// What an effect gives the permanent spell `object`: the permanent enters
/// with these abilities too (rules 400.7a and 614.12).
fn granted_on_the_stack(
    engine: &MagicEngine,
    object: ObjectId,
    held: &[AbilityDefId],
) -> Vec<AbilityDefId> {
    let spell = engine
        .state
        .objects()
        .get(object)
        .is_some_and(|state| matches!(state.role, ObjectRole::Spell(_)));
    if !spell {
        return Vec::new();
    }
    engine
        .rules_query()
        .current_characteristics(object)
        .map(|current| {
            current
                .abilities
                .iter()
                .copied()
                .filter(|ability| !held.contains(ability))
                .collect()
        })
        .unwrap_or_default()
}

/// What the card has perpetually gained, which applies to its own entry.
pub(super) fn gained(object: Option<&ObjectState>) -> Vec<AbilityDefId> {
    object
        .map(|state| crate::state::perpetual::granted_abilities(&state.designations).collect())
        .unwrap_or_default()
}
