//! Modular uses the ordinary target announcement and checkpointable optional resolution.
use crate::game::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, PlayerId};

const HOST: &str = "00000000-0000-4000-8000-00000000a043";
const RECEIVER: &str = "00000000-0000-4000-8000-00000000b043";
const REMOVAL: &str = "00000000-0000-4000-8000-00000000c043";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a043","name":"Generic Modular Host","layout":"normal","type_line":"Artifact Creature","mana_cost":"{0}","power":"0","toughness":"0","oracle_text":"Modular 2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000b043","name":"Generic Modular Receiver","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"3","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000c043","name":"Generic Modular Removal","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Destroy target creature."}"#,
);

fn pending(engine: &mut MagicEngine, driver: &mut Driver, target: bool) {
    for _ in 0..4 {
        if if target {
            engine.pending_target_decision().is_some()
        } else {
            engine.pending_object_choice_decision().is_some()
        } {
            return;
        }
        let outcome = driver.pass_holder(engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::Suspended(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("modular decision must arrive in one priority round");
}

pub(in crate::game) fn modular_optional_placement_and_decline_survive_checkpoint() {
    for accept in [true, false] {
        let pack = node_fixture_pack(CARDS);
        let setup = crate::PuzzleSetup {
            life: [20, 20],
            cards: [
                (HOST, PlayerId(1), ZoneKind::Battlefield, 5),
                (RECEIVER, PlayerId(2), ZoneKind::Battlefield, 0),
                (REMOVAL, PlayerId(1), ZoneKind::Hand, 0),
            ]
            .map(|(oracle, owner, zone, counters)| crate::PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: counters,
                attached_to: None,
            })
            .into(),
        };
        let mut engine =
            MagicEngine::new_puzzle(MatchId([43; 16]), [43; 32], pack, &setup).unwrap();
        let mut driver = Driver::new();
        let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
        let receiver = object_in(&engine, None, ZoneKind::Battlefield, RECEIVER);
        let removal = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, REMOVAL);
        driver.cast_target(&mut engine, PlayerId(1), removal, Target::Object(host));
        pending(&mut engine, &mut driver, true);
        assert_recipient_roots(&engine);
        let targets = engine.pending_target_decision().unwrap();
        assert_eq!(targets.player, PlayerId(1));
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(
            &mut engine,
            PlayerId(1),
            targets.choose_single(Target::Object(receiver)).unwrap(),
        );
        pending(&mut engine, &mut driver, false);
        let choice = engine.pending_object_choice_decision().unwrap();
        assert_eq!(choice.player, PlayerId(1));
        assert_eq!(choice.candidates.len(), 1);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            assert_eq!(
                graph.pending_object_choice.is_some(),
                viewer == choice.player
            );
        }
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        driver.next_command = engine.pending_command_id().unwrap().0;
        let command = if accept {
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: choice.candidates[0],
            }
        } else {
            choice.cancel()
        };
        driver.commit(&mut engine, PlayerId(1), command);
        assert_recipient_roots(&engine);
        assert_eq!(
            engine
                .state
                .objects()
                .get(receiver)
                .unwrap()
                .counters
                .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                .map_or(0, |count| count.get()),
            if accept { 5 } else { 0 }
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .is_empty()
        );
    }
}
