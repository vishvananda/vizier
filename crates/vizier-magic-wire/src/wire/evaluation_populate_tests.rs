use super::{decode, encode, private};
use crate::state::{EvaluationRequest, PopulateInstruction};
use prost::Message;
use vizier_core::PlayerId;

pub(crate) fn populate_request_round_trips_and_rejects_invalid_count_or_controller() {
    for remaining in [1, 2, 1000] {
        let original = EvaluationRequest::Populate(PopulateInstruction {
            controller: PlayerId(2),
            remaining,
        });
        let bytes = encode(&original).encode_to_vec();
        let decoded = private::EvaluationRequest::decode(bytes.as_slice()).expect("protobuf");
        assert_eq!(decode(decoded).expect("typed request"), original);
    }
    for remaining in [0, -1] {
        let invalid = private::EvaluationRequest {
            kind: Some(private::evaluation_request::Kind::Populate(
                private::EvaluationPopulate {
                    controller: Some(super::encode_player(PlayerId(2))),
                    remaining,
                },
            )),
        };
        assert!(decode(invalid).is_err());
    }
    let missing_controller = private::EvaluationRequest {
        kind: Some(private::evaluation_request::Kind::Populate(
            private::EvaluationPopulate {
                controller: None,
                remaining: 1,
            },
        )),
    };
    assert!(decode(missing_controller).is_err());
}
