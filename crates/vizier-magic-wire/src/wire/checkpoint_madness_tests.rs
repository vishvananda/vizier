//! A history election alone must not turn a priority pass into permission to cast.
use super::*;

pub(super) fn priority_pass_cannot_forge_hand_cast_using_an_object_election() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let land = pack.id_for_oracle(MOUNTAIN).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [6; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![bolt, land]),
            (PlayerId(2), vec![land; 2]),
        ],
        2,
    )
    .unwrap();
    let card = object(&engine, bolt, ZoneKind::Hand);
    let unrelated = object(&engine, land, ZoneKind::Hand);
    let outcome = engine.submit(meta(&engine, 1), MagicCommand::CastSpell { object: card });
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
    let bytes = encode_checkpoint_bytes(&engine);
    assert!(decode_checkpoint_bytes(&bytes, pack.clone()).is_ok());
    for selected in [None, Some(unrelated), Some(card)] {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_ref().unwrap();
        let key = (cursor.meta.actor, cursor.meta.command_id);
        let stored = record.idempotency.get_mut(&key).unwrap();
        stored.command = MagicCommand::PassPriority;
        if let Some(object) = selected {
            stored.resumes.push(crate::StoredResume {
                meta: stored.meta,
                command: MagicCommand::ChooseObject {
                    decision_id: cursor.decision,
                    decision_revision: cursor.decision_revision,
                    object,
                },
            });
        }
        // Native source-region validation admits the ordinary hand cast.
        // The wire boundary must independently refuse its forged parent.
        let forged = MagicEngine::from_serialization_record(pack.clone(), record).unwrap();
        let denied = decode_checkpoint_bytes(&encode_checkpoint_bytes(&forged), pack.clone())
            .err()
            .expect("forged casting parent refused");
        assert_eq!(
            denied.kind,
            if selected == Some(card) {
                WireErrorKind::InvalidInFlight
            } else {
                WireErrorKind::InFlightOutcomeMismatch
            }
        );
    }
}
