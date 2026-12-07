//! Public game designation transport and malformed-input rejection.
use super::*;

#[test]
fn public_day_night_round_trips_and_rejects_missing_or_unknown_designations() {
    use vizier_magic::state::DayNight;
    let pack = pack();
    let engine = game(&pack, 0);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut graph = engine.semantic_reference_graph(viewer).unwrap();
        for designation in [DayNight::Neither, DayNight::Day, DayNight::Night] {
            graph.day_night = designation;
            let bytes = encode_reference_graph(&graph).unwrap();
            assert_eq!(decode_reference_graph(&bytes, &pack).unwrap(), graph);
            let mut message = proto::ReferenceGraph::decode(&*bytes).unwrap();
            for invalid in [None, Some(-1), Some(3)] {
                message.day_night = invalid;
                assert!(decode_reference_graph(&message.encode_to_vec(), &pack).is_err());
            }
        }
    }
}
