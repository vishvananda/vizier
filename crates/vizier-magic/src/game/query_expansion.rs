//! Name-provenance queries shared by typed selectors.

use vizier_content_magic::ExpansionCode;

use crate::state::{CharacteristicRules, MagicState, ObjectReference};

pub(in crate::game) fn object_has_original_expansion(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    object: &ObjectReference,
    expansion: ExpansionCode,
) -> Option<bool> {
    let occurrence = match object {
        ObjectReference::Live(id) => state.objects().get(*id)?,
        ObjectReference::LastKnown(id) => &state.last_known.get(*id)?.object,
    };
    if occurrence
        .representation
        .card_like()
        .is_some_and(|card| card.face.face_down.is_some())
    {
        // This selector reads current name provenance, not physical printing.
        // Face-down objects have no name; their unknown printing stays unknown.
        return Some(false);
    }
    let name = match object {
        ObjectReference::Live(object) => {
            crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
                .ok()?
                .name
        }
        ObjectReference::LastKnown(last_known) => {
            state.last_known.get(*last_known)?.characteristics.name
        }
    };
    let definition = pack.catalog().definition_for_name(name)?;
    Some(
        pack.get(definition)?
            .original_set_codes
            .binary_search(&expansion)
            .is_ok(),
    )
}
