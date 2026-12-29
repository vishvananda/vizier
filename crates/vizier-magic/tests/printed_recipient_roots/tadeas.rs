//! The printed attacker's power restricts blockers in independently decoded roots.
use crate::common::{pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TADEAS: &str = "b4b5b928-8b98-4f65-9f15-212859874fe4";
const BEAR: &str = "14c8f55d-d177-4f25-a931-ebeb9e6062a0";
const SOURCE: &str = concat!(
    r#"{"oracle_id":"b4b5b928-8b98-4f65-9f15-212859874fe4","name":"Tadeas, Juniper Ascendant","layout":"normal","mana_cost":"{2}{G}{W}","type_line":"Legendary Creature — Human Monk","power":"1","toughness":"3","oracle_text":"Reach\nTadeas has hexproof unless it's attacking.\nWhenever a creature you control with reach attacks, untap it and it can't be blocked by creatures with greater power this combat.\nWhenever one or more creatures you control deal combat damage to a player, draw a card."}"#,
    "\n",
    r#"{"oracle_id":"14c8f55d-d177-4f25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}"#,
);

fn scene(counters: u32) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let cards = [(TADEAS, A, counters), (BEAR, B, 0)]
        .into_iter()
        .map(|(oracle, owner, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([230; 16]),
        [231; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn pass_window(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

fn blocking_scene(counters: u32) -> MagicEngine {
    let mut game = scene(counters);
    let mut id = 1;
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase,
        PhaseKind::PrecombatMain
    );
    pass_window(&mut game, &mut id);
    pass_window(&mut game, &mut id);
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.step, Some(StepKind::DeclareAttackers));
    assert_eq!(flow.flow().priority, PriorityState::Unavailable);
    let attacker = object_in(&game, None, ZoneKind::Battlefield, TADEAS);
    assert!(matches!(
        submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: vec![attacker],
                defender: B,
                bands: Vec::new(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    pass_window(&mut game, &mut id); // Resolve the attack trigger.
    pass_window(&mut game, &mut id); // Enter the blocker declaration.
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.step, Some(StepKind::DeclareBlockers));
    assert_eq!(flow.flow().priority, PriorityState::Unavailable);
    game
}

fn block_command(game: &MagicEngine) -> MagicCommand {
    MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment {
            attacker: object_in(game, None, ZoneKind::Battlefield, TADEAS),
            blocker: object_in(game, None, ZoneKind::Battlefield, BEAR),
        }],
    }
}

#[test]
fn event_attacker_power_restriction_survives_both_recipient_wire_roots() {
    for counters in [0, 1, 2] {
        let native = blocking_scene(counters);
        let attacker = object_in(&native, None, ZoneKind::Battlefield, TADEAS);
        let blocker = object_in(&native, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(
            native
                .current_characteristics(attacker)
                .unwrap()
                .power
                .unwrap()
                .get(),
            1 + i64::from(counters)
        );
        assert_eq!(
            native
                .current_characteristics(blocker)
                .unwrap()
                .power
                .unwrap()
                .get(),
            2
        );
        let mut direct = native.clone();
        let command = block_command(&direct);
        let before = direct.state().clone();
        let mut id = 100;
        let outcome = submit(&mut direct, &mut id, B, command);
        assert_eq!(matches!(outcome, MagicOutcome::Committed(_)), counters >= 1);
        if counters == 0 {
            assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
            assert_eq!(direct.state(), &before);
        }
        for viewer in [A, B] {
            // `root` encodes and decodes this viewer's actual PlayerView before
            // reconstructing a separate engine and mapping its own handles.
            let mut restored = root(&native, viewer).expect("independent recipient combat root");
            let attacker = object_in(&restored, None, ZoneKind::Battlefield, TADEAS);
            let blocker = object_in(&restored, None, ZoneKind::Battlefield, BEAR);
            assert_eq!(
                restored
                    .current_characteristics(attacker)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                1 + i64::from(counters)
            );
            assert_eq!(
                restored
                    .current_characteristics(blocker)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                2
            );
            let command = block_command(&restored);
            let mut projection = ViewerProjection::for_player_view(B, 7);
            match restored.player_view_action_for_command(&mut projection, B, &command) {
                Ok(action) => {
                    let action = vizier_magic_wire::decode_recipient_action(
                        &vizier_magic_wire::encode_recipient_action(&action),
                    )
                    .unwrap();
                    assert!(
                        restored
                            .player_view_dispatch(
                                &mut ViewerProjection::for_player_view(A, 7),
                                &action,
                                ActorId(101),
                                ClientCommandId(1),
                            )
                            .is_err()
                    );
                    let (meta, bound) = restored
                        .player_view_dispatch(
                            &mut projection,
                            &action,
                            ActorId(102),
                            ClientCommandId(1),
                        )
                        .unwrap();
                    assert_eq!(bound, command);
                    let before = restored.state().clone();
                    let outcome = restored.submit(meta, bound);
                    assert_eq!(matches!(outcome, MagicOutcome::Committed(_)), counters >= 1);
                    if counters == 0 {
                        assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
                        assert_eq!(restored.state(), &before);
                    }
                }
                Err(_) => assert_eq!(counters, 0, "equal or smaller blocker must be offered"),
            }
        }
    }
}
