//! The resolutions that wait for an event body in the recipient graph.
#![forbid(clippy::wildcard_enum_match_arm)]

use prost::Message as _;
use vizier_magic::{SemanticCallerFrame, SemanticObjectReference, SemanticTimestamp};
use vizier_protocol::vizier::mtg::private::v2 as private;

use super::{WireError, WireErrorKind, Wired, ids, proto};
use crate::wire::{decode_reference, encode_reference};

/// The number of objects that one waiting resolution can hold.
const MAXIMUM_FRAME_OBJECTS: usize = vizier_magic::MAX_ENUMERATED_OBJECT_POSITIONS;

fn missing() -> WireError {
    WireError::new(WireErrorKind::MissingField, "graph.caller_frames")
}

fn encode_object(object: SemanticObjectReference) -> Wired<proto::RecordedObject> {
    Ok(proto::RecordedObject {
        reference: Some(encode_reference(&ids::reference(&object)?)),
    })
}

fn decode_object(object: proto::RecordedObject) -> Wired<SemanticObjectReference> {
    ids::semantic_reference(&decode_reference(object.reference.ok_or_else(missing)?)?)
}

pub(super) fn encode(frame: &SemanticCallerFrame) -> Wired<proto::CallerFrame> {
    Ok(proto::CallerFrame {
        object: Some(encode_object(frame.object)?),
        since: frame.since.map(|time| time.0),
        draw_floor: frame.draw_floor,
        illegal_slots: frame.illegal_slots.clone(),
        evaluation: crate::wire::evaluation::encode_bound(&frame.evaluation).encode_to_vec(),
        objects: frame
            .objects
            .iter()
            .copied()
            .map(encode_object)
            .collect::<Wired<_>>()?,
    })
}

pub(super) fn decode(frames: Vec<proto::CallerFrame>) -> Wired<Vec<SemanticCallerFrame>> {
    if frames.len() > vizier_magic::state::MAXIMUM_CALLER_FRAMES {
        return Err(missing());
    }
    frames
        .into_iter()
        .map(|frame| {
            if frame.objects.len() > MAXIMUM_FRAME_OBJECTS
                || frame.evaluation.len() > crate::wire::MAXIMUM_CHECKPOINT_BYTES
            {
                return Err(missing());
            }
            let evaluation = private::ProgramEvaluation::decode(frame.evaluation.as_slice())
                .map_err(|_| missing())?;
            Ok(SemanticCallerFrame {
                object: decode_object(frame.object.ok_or_else(missing)?)?,
                since: frame.since.map(SemanticTimestamp),
                draw_floor: frame.draw_floor,
                illegal_slots: frame.illegal_slots,
                evaluation: Box::new(crate::wire::evaluation::decode_bound(evaluation)?),
                objects: frame
                    .objects
                    .into_iter()
                    .map(decode_object)
                    .collect::<Wired<_>>()?,
            })
        })
        .collect()
}
