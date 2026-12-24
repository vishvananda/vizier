use super::*;
use crate::state::{BasicLandSearchInstruction, EvaluationRequest, ProgramEvaluation};
use vizier_core::PlayerId;

pub(super) fn modal_search_cursor_round_trips() {
    let (_, continuation) = super::tests::scalar_fixture();
    for (splice_ordinal, mode_ordinal, tapped) in [
        (None, Some(2), false),
        (None, Some(2), true),
        (Some(0), None, false),
        (Some(0), None, true),
    ] {
        let value = ProgramEvaluation {
            caller: None,
            program: vizier_content_magic::ProgramId::from_index(0),
            splice_ordinal,
            mode_ordinal,
            completed_mode_credit: 9,
            clash_replenished_work: 0,
            completed_vote: None,
            entry_copy_answers: Vec::new(),
            awaits_discard_placement: tapped,
            continuation: continuation.clone(),
            requests: [EvaluationRequest::BasicLandSearch(
                BasicLandSearchInstruction {
                    player: PlayerId(0),
                    tapped,
                },
            )]
            .into(),
        };
        let bytes = encode_bound(&value).encode_to_vec();
        let decoded =
            decode_bound(private::ProgramEvaluation::decode(bytes.as_slice()).unwrap()).unwrap();
        assert_eq!(decoded, value);
        assert_eq!(encode_bound(&decoded).encode_to_vec(), bytes);
    }
}
