//! Assembly of a fresh stack ability after its local semantic payload is known.
//! The caller owns cost/choice interpretation; the reducer owns admission.
use std::collections::BTreeMap;

use crate::state::{
    MagicState, ObjectProvenance, ObjectRole, ObjectState, Representation, StackAbilityState,
    ZoneKind,
};
use vizier_core::ObjectId;

/// All payload references must already belong to this independent engine. This
/// trusted constructor is not a public checkpoint or recipient-state importer.
/// Representation identity is derived from the same payload installed as the
/// role, so source/definition/instance cannot disagree at construction.
pub(in crate::game) fn ability(
    state: &MagicState,
    id: ObjectId,
    ability: StackAbilityState,
) -> ObjectState {
    ObjectState {
        id,
        game: state.active_game_id(),
        location: super::query::location(state, ZoneKind::Stack, None),
        representation: Representation::Ability {
            instance: ability.instance,
            definition: ability.definition,
            source: ability.source.clone(),
        },
        role: ObjectRole::StackAbility(vizier_core::Shared::new(ability)),
        keyword_counter_stamps: None,
        counters: BTreeMap::new(),
        designations: crate::state::SharedDesignationSet::new(),
        provenance: ObjectProvenance::created(id, state.next_event),
        created_at: state.next_timestamp,
        entered_location_at: state.next_timestamp,
    }
}
