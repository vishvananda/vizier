use super::request;
use crate::state::{AttackingCopyInstruction, EvaluationRequest, LastKnownId, ObjectReference};
use vizier_content_magic::{AbilityDefId, TokenDefId};
use vizier_core::{ObjectId, PlayerId};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn attacking_copy_request_round_trips_and_requires_its_source() {
    for source in [
        ObjectReference::Live(ObjectId::from_parts(7, 2)),
        ObjectReference::LastKnown(LastKnownId::from_index(4)),
    ] {
        let value = EvaluationRequest::AttackingCopies(AttackingCopyInstruction {
            source,
            definition: TokenDefId::from_index(3),
            ability: AbilityDefId::from_index(5),
            controller: PlayerId(1),
            defending_player: PlayerId(2),
        });
        let encoded = request::encode(&value);
        assert_eq!(request::decode(encoded.clone()).unwrap(), value);
        let Some(private::evaluation_request::Kind::AttackingCopies(mut copy)) = encoded.kind
        else {
            panic!("typed request tag");
        };
        copy.source = None;
        assert!(
            request::decode(private::EvaluationRequest {
                kind: Some(private::evaluation_request::Kind::AttackingCopies(copy)),
            })
            .is_err()
        );
    }
}
