use super::*;

pub(super) fn assert_chosen_split_face_round_trips_in_pending_cast() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let face = pack.catalog().card(bolt).expect("card").default_face;
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [
            (PlayerId(1), vec![bolt, mountain]),
            (PlayerId(2), vec![bolt, mountain]),
        ],
        2,
    )
    .expect("engine");
    let land = object(&engine, mountain, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let spell = object(&engine, bolt, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    let mut pending = engine
        .serialization_record()
        .in_flight
        .expect("pending cast");
    pending.cast_face = Some(face);
    pending.refresh_hash();
    let decoded = decode_in_flight(encode_in_flight(&pending), MatchId([6; 16]))
        .expect("cast face checkpoint");
    assert_eq!(decoded, pending);
}
