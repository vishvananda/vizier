//! The base power and toughness that an entry gives are copiable values of
//! the permanent (rules 613.2 and 707.2).

use vizier_core::ObjectId;

use super::{EngineFault, MagicEngine};
use crate::state::{CopyState, GameInt, ObjectReference};

/// `copy`, or else the card's own values, with this power and toughness.
pub(super) fn copy(
    view: &MagicEngine,
    object: ObjectId,
    copy: Option<CopyState>,
    (power, toughness): (GameInt, GameInt),
) -> Result<CopyState, EngineFault> {
    let mut copy = match copy {
        Some(copy) => copy,
        None => CopyState {
            established_at: view.state.next_timestamp,
            copiable: super::copy_entry::values(view, object)
                .ok_or(EngineFault::Characteristics)?,
            copied_from: ObjectReference::Live(object),
            creator: super::object_provenance::creator_of_copy(
                view,
                &ObjectReference::Live(object),
            ),
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        },
    };
    copy.copiable.power = Some(power);
    copy.copiable.toughness = Some(toughness);
    Ok(copy)
}
