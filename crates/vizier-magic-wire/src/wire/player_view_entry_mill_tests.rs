//! Both recipients' issued views round-trip through mill and its optional choice.
use super::*;
use crate::{decode_checkpoint_bytes, encode_checkpoint_bytes};
use vizier_core::MatchId;

fn round_trip(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let original = view_for(engine, viewer);
        let bytes = encode_player_view(&original).expect("encode mill view");
        let decoded = decode_player_view(&bytes, engine.card_pack()).expect("decode mill view");
        assert_eq!(decoded, original);
        assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
    }
}

pub(super) fn entry_mill_views_round_trip_initial_entry_choice_and_resolution() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/entry-mill-recovery.jsonl"
    )))
    .unwrap();
    let cards = [
        ("Generic Recovering Miller", ZoneKind::Hand),
        ("Generic Land", ZoneKind::Graveyard),
        ("Generic Filler", ZoneKind::Library),
        ("Generic Filler", ZoneKind::Library),
        ("Generic Filler", ZoneKind::Library),
        ("Generic Land", ZoneKind::Library),
    ]
    .map(|(name, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([221; 16]),
        [222; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    round_trip(&engine);
    let source = engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)?;
            (region.kind == ZoneKind::Hand).then_some(id)
        })
        .unwrap();
    let mut command = 1;
    crate::legend_wire_support::commit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..8 {
        if engine.pending_value_decision().is_some() {
            break;
        }
        let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
        let outcome = engine.submit(
            crate::legend_wire_support::meta(&engine, holder, command),
            MagicCommand::PassPriority,
        );
        command += 1;
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{outcome:?}"
        );
        round_trip(&engine);
    }
    let offer = engine.pending_value_decision().expect("recovery offer");
    let meta = crate::legend_wire_support::decision_meta(&engine, PlayerId(1));
    let accepted = engine.submit(
        meta,
        MagicCommand::ChooseValue {
            decision_id: offer.id,
            decision_revision: offer.expected_revision,
            value: crate::state::DecisionValue::Bool(true),
        },
    );
    assert!(
        matches!(accepted, MagicOutcome::SuspendedObjectGroup(_)),
        "{accepted:?}"
    );
    round_trip(&engine);
    let checkpoint = encode_checkpoint_bytes(&engine);
    let restored = decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone())
        .expect("pending land-choice checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let decision = engine.pending_object_group_decision().expect("land choice");
    let choices = decision.candidates.clone();
    assert_eq!(choices.len(), 2);
    let choice = decision.choose(vec![choices[0]]).unwrap();
    let meta = crate::legend_wire_support::decision_meta(&engine, PlayerId(1));
    assert!(matches!(
        engine.submit(meta, choice),
        MagicOutcome::Committed(_)
    ));
    round_trip(&engine);
    assert_eq!(
        engine
            .state()
            .active_objects()
            .filter(|(_, object)| {
                engine
                    .state()
                    .root_instance()
                    .regions
                    .get(object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Library)
            })
            .count(),
        2
    );
    let bytes = encode_checkpoint_bytes(&engine);
    let decoded = decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
    assert_eq!(
        decoded.serialization_record(),
        engine.serialization_record()
    );
}
