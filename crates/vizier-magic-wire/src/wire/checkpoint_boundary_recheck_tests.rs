use super::*;

fn ready() -> (MagicEngine, CardPack) {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000001987","name":"Boundary Clock","layout":"normal","mana_cost":"","type_line":"Artifact","oracle_text":"At the beginning of each player's upkeep, this artifact deals 1 damage to that player."}"#).unwrap();
    let definition = pack.id_for_name("Boundary Clock").unwrap();
    let mut cards = vec![vizier_magic::PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }];
    for owner in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..4).map(|_| vizier_magic::PuzzleCard {
            definition,
            owner,
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let engine = MagicEngine::new_puzzle(
        MatchId([6; 16]),
        [18; 32],
        pack.clone(),
        &vizier_magic::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, pack)
}

#[test]
fn upkeep_placement_recheck_restores_without_reobserving_the_turn_event() {
    let (mut engine, pack) = ready();
    engine.set_work_budget(1).unwrap();
    for command_id in 1..64 {
        let view = engine.project(PlayerId(1));
        let (player, command) = if let Some(holder) = view.priority.holder {
            (holder, MagicCommand::PassPriority)
        } else {
            let active = view.turn.active_player.unwrap();
            match view.turn.step {
                Some(StepKind::DeclareAttackers) => (
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender: PlayerId(3 - active.0),
                        attacker_defenders: Vec::new(),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => (
                    PlayerId(3 - active.0),
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected step: {step:?}"),
            }
        };
        let meta = player_meta(&engine, player, command_id);
        let mut direct = engine.clone();
        direct.set_work_budget(64).unwrap();
        let expected = direct.submit(meta, command.clone());
        assert!(
            matches!(expected, MagicOutcome::Committed(_)),
            "{expected:?}"
        );
        let result = engine.submit_tracked(meta, command.clone());
        if !matches!(result.outcome, MagicOutcome::WorkYield(_)) {
            assert_eq!(result.outcome, expected);
            continue;
        }
        let bytes = encode_checkpoint_bytes(&engine);
        let checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
        let work = checkpoint.boundary_work.as_ref().unwrap();
        assert!(
            work.observed_through.is_some(),
            "the upkeep event has already been observed"
        );
        assert_eq!(direct.project(PlayerId(1)).stack.len(), 1);
        let mut malformed = checkpoint.clone();
        malformed.boundary_work.as_mut().unwrap().observed_through =
            Some(core::EventSeq { value: u64::MAX });
        assert!(decode_checkpoint_bytes(&malformed.encode_to_vec(), pack.clone()).is_err());
        let mut restored =
            decode_checkpoint_bytes(&bytes, pack.clone()).expect("placement recheck checkpoint");
        assert_eq!(encode_checkpoint_bytes(&restored), bytes);
        let retry = restored.submit_tracked(meta, command.clone());
        assert!(retry.replayed);
        assert_eq!(retry.outcome, result.outcome);
        let completed = restored.resume_work_tracked().unwrap();
        assert_eq!(completed.outcome, expected);
        assert_eq!(restored.state(), direct.state());
        assert_eq!(restored.batches(), direct.batches());
        assert_eq!(
            restored.project(PlayerId(1)).stack.len(),
            1,
            "no duplicate upkeep trigger"
        );
        assert!(restored.submit_tracked(meta, command).replayed);
        return;
    }
    panic!("the upkeep placement must yield for its recheck");
}
