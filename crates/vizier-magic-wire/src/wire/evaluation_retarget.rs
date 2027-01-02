//! The saved form of a change of targets that waits in a sequence.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_protocol::vizier::mtg::private::v2 as private;

use super::super::super::{
    WireError, decode_player, decode_reference, encode_player, encode_reference, required,
};
use crate::state::RetargetInstruction;

pub(super) fn encode(request: &RetargetInstruction) -> private::EvaluationRetarget {
    private::EvaluationRetarget {
        controller: Some(encode_player(request.controller)),
        target: Some(encode_reference(&request.target)),
        chooser: request.chooser.map(encode_player),
        rule: request.rule.operand(),
        named: request.named.as_ref().map(encode_reference),
    }
}

pub(super) fn decode(
    request: private::EvaluationRetarget,
) -> Result<RetargetInstruction, WireError> {
    Ok(RetargetInstruction {
        controller: decode_player(required(
            request.controller,
            "evaluation.retarget.controller",
        )?),
        target: decode_reference(required(request.target, "evaluation.retarget.target")?)?,
        chooser: request.chooser.map(decode_player),
        rule: vizier_content_magic::RetargetRule::from_operand(request.rule)
            .ok_or_else(super::super::invalid)?,
        named: request.named.map(decode_reference).transpose()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_of_targets_with_an_unknown_rule_is_refused() {
        let mut saved = encode(&RetargetInstruction {
            controller: vizier_core::PlayerId(1),
            target: crate::state::ObjectReference::Live(vizier_core::ObjectId::from_parts(1, 1)),
            chooser: None,
            rule: vizier_content_magic::RetargetRule::from_operand(0).expect("retarget rule"),
            named: None,
        });
        assert!(decode(saved.clone()).is_ok());
        saved.rule = i64::MAX;
        assert!(decode(saved).is_err());
    }
}
