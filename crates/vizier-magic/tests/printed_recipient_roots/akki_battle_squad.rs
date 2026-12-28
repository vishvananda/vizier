#![forbid(clippy::wildcard_enum_match_arm)]
//! Printed Akki trigger, extra combat, and turn limit across serialized recipient roots.
use crate::common::{pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AKKI: &str = "5bd81d2f-46a1-4536-92e7-28c7e1892735";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const RIDER: &str = "e1ca5c24-bbd8-4eed-bb2b-17163f90e72b";

fn fixture(track_eligibility: bool) -> MagicEngine {
    const CARDS: &str = include_str!("akki-battle-squad-sources.jsonl");
    // Season of the Witch enables attack history without entering play.
    let pack = if track_eligibility {
        wire_pack(concat!(
            include_str!("akki-battle-squad-sources.jsonl"),
            "\n",
            include_str!("attack-eligibility.jsonl")
        ))
    } else {
        wire_pack(CARDS)
    };
    let rows = [
        (AKKI, false, 0),
        (BEAR, false, 1),
        (GIANT, false, 1),
        (RIDER, true, 1),
    ];
    let cards = rows
        .into_iter()
        .map(|(oracle, tapped, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: A,
            zone: ZoneKind::Battlefield,
            tapped,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([181; 16]),
        [181; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn tapped(game: &MagicEngine, oracle: &str) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let context = game.state().active_flow_context().unwrap();
    let state = context.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("printed creature must be a permanent")
    };
    permanent.tapped
}

fn stack_count(game: &MagicEngine) -> usize {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn step(game: &MagicEngine) -> Option<StepKind> {
    game.state().active_flow_context().unwrap().flow().turn.step
}

fn advance_to(game: &mut MagicEngine, id: &mut u64, desired: StepKind) {
    for _ in 0..40 {
        if step(game) == Some(desired) {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat step was not reached");
}

fn declare(game: &mut MagicEngine, id: &mut u64) {
    let attackers =
        [BEAR, GIANT].map(|oracle| object_in(game, None, ZoneKind::Battlefield, oracle));
    let command = MagicCommand::DeclareAttackers {
        attackers: attackers.to_vec(),
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .expect("attacker can bind the issued declaration");
    let encoded = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&encoded).expect("attack action wire");
    assert_eq!(decoded, action);
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(B, 7),
            &decoded,
            ActorId(102),
            ClientCommandId(*id)
        )
        .is_err(),
        "wrong authority"
    );
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command,
        )
        .is_err(),
        "opponent cannot bind the attacker's declaration"
    );
    let (meta, bound) = game
        .player_view_dispatch(
            &mut projection,
            &decoded,
            ActorId(101),
            ClientCommandId(*id),
        )
        .expect("issued declaration dispatch");
    assert_eq!(bound, command);
    // An issued declaration cannot authorize substituting a duplicate attacker.
    // Test against an isolated copy so the real issued action remains usable.
    let mut substituted = game.clone();
    let before = substituted.state().canonical_hash();
    let duplicate = MagicCommand::DeclareAttackers {
        attackers: vec![attackers[0], attackers[0]],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let outcome = substituted.submit(meta, duplicate);
    assert!(
        matches!(outcome, MagicOutcome::Rejected(_)),
        "duplicate attacker: {outcome:?}"
    );
    assert_eq!(substituted.state().canonical_hash(), before);
    assert!(matches!(
        game.submit(meta, bound),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
    // The same creatures are still visible. Their handles can still name
    // them, but the attack is no longer offered or legal.
    let mut replay = game.clone();
    let before = replay.state().canonical_hash();
    assert!(
        replay
            .player_view_action_for_command(&mut projection, A, &command)
            .is_err(),
        "the attack declaration has already been consumed"
    );
    let mut stale = meta;
    stale.command_id = ClientCommandId(*id);
    assert!(matches!(
        replay.submit(stale, command.clone()),
        MagicOutcome::Rejected(vizier_magic_wire::CommandRejection::StaleRevision)
    ));
    assert_eq!(replay.state().canonical_hash(), before);
    if let Ok((fresh, repeated)) = replay.player_view_dispatch(
        &mut projection,
        &decoded,
        ActorId(101),
        ClientCommandId(*id + 1),
    ) {
        assert_eq!(repeated, command);
        assert!(matches!(
            replay.submit(fresh, repeated),
            MagicOutcome::Rejected(
                vizier_magic_wire::CommandRejection::AttackDeclarationUnavailable
            )
        ));
        assert_eq!(replay.state().canonical_hash(), before);
    }
}

fn no_blocks(game: &mut MagicEngine, id: &mut u64) {
    advance_to(game, id, StepKind::DeclareBlockers);
    assert!(matches!(
        submit(
            game,
            id,
            B,
            MagicCommand::DeclareBlockers { blocks: Vec::new() }
        ),
        MagicOutcome::Committed(_)
    ));
}

fn finish_from_pending(game: &mut MagicEngine, id: &mut u64) {
    assert_eq!(
        stack_count(game),
        1,
        "one trigger for simultaneous attackers"
    );
    assert!(tapped(game, BEAR) && tapped(game, GIANT) && tapped(game, RIDER));
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert_eq!(stack_count(game), 0);
    assert!(!tapped(game, BEAR) && !tapped(game, GIANT) && !tapped(game, RIDER));
    assert!(!tapped(game, AKKI));
    no_blocks(game, id);
    advance_to(game, id, StepKind::DeclareAttackers);
    declare(game, id);
    assert_eq!(
        stack_count(game),
        0,
        "the second combat cannot trigger again this turn"
    );
    assert!(tapped(game, BEAR) && tapped(game, GIANT));
    no_blocks(game, id);
    for _ in 0..40 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PostcombatMain
        {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("additional combat did not finish");
}

#[test]
fn printed_akki_extra_combat_and_once_per_turn_survive_both_recipient_roots() {
    check_extra_combat(false);
    check_extra_combat(true);
}

fn check_extra_combat(track_eligibility: bool) {
    let mut game = fixture(track_eligibility);
    let mut id = 1;
    advance_to(&mut game, &mut id, StepKind::DeclareAttackers);
    for viewer in [A, B] {
        let mut initial = root(&game, viewer).expect("serialized initial recipient root");
        let mut initial_id = 100 + u64::from(viewer.0) * 100;
        assert!(!tapped(&initial, AKKI) && tapped(&initial, RIDER));
        declare(&mut initial, &mut initial_id);
        let akki = object_in(&initial, None, ZoneKind::Battlefield, AKKI);
        let context = initial.state().active_flow_context().unwrap();
        let source = context.objects().find(|(id, _)| *id == akki).unwrap().1;
        let marks = &source.designations;
        assert_eq!(marks.len(), 1 + usize::from(track_eligibility));
        assert_eq!(
            marks
                .iter()
                .any(|mark| mark.kind == vizier_magic_wire::state::COULD_ATTACK),
            track_eligibility
        );
        if track_eligibility {
            assert_ne!(marks[0].id, marks[1].id);
        }
        for pending_viewer in [A, B] {
            let mut pending = root(&initial, pending_viewer).expect("serialized trigger root");
            let mut pending_id =
                1000 + u64::from(viewer.0) * 100 + u64::from(pending_viewer.0) * 10;
            finish_from_pending(&mut pending, &mut pending_id);
            for final_viewer in [A, B] {
                let final_root = root(&pending, final_viewer).expect("serialized completed root");
                assert!(tapped(&final_root, BEAR) && tapped(&final_root, GIANT));
                assert!(!tapped(&final_root, RIDER) && !tapped(&final_root, AKKI));
                assert_eq!(stack_count(&final_root), 0);
                assert_eq!(
                    final_root
                        .state()
                        .active_flow_context()
                        .unwrap()
                        .flow()
                        .turn
                        .phase,
                    PhaseKind::PostcombatMain
                );
            }
        }
        finish_from_pending(&mut initial, &mut initial_id);
    }
}
