//! The saved form of the copies that wait for their new targets.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::super::{
    WireError, decode_player, decode_reference, encode_player, encode_reference, required,
};
use crate::state::StackCopyInstruction;

pub(super) fn encode(request: &StackCopyInstruction) -> private::EvaluationStackCopy {
    private::EvaluationStackCopy {
        source: Some(encode_reference(&request.source)),
        controller: Some(encode_player(request.controller)),
        count: u32::from(request.count),
        loyalty_x: request.loyalty_x,
        may_choose_new_targets: request.may_choose_new_targets,
        exceptions: request
            .exceptions
            .map(vizier_content_magic::TokenDefId::index),
        permanent_exceptions: request.permanent_exceptions,
    }
}

pub(super) fn decode(
    request: private::EvaluationStackCopy,
) -> Result<StackCopyInstruction, WireError> {
    let count = u16::try_from(request.count)
        .ok()
        .filter(|count| *count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .ok_or_else(super::super::invalid)?;
    Ok(StackCopyInstruction {
        source: decode_reference(required(request.source, "evaluation.stack_copy.source")?)?,
        controller: decode_player(required(
            request.controller,
            "evaluation.stack_copy.controller",
        )?),
        count,
        loyalty_x: request.loyalty_x,
        may_choose_new_targets: request.may_choose_new_targets,
        exceptions: request
            .exceptions
            .map(vizier_content_magic::TokenDefId::from_index),
        permanent_exceptions: request.permanent_exceptions,
    })
}
