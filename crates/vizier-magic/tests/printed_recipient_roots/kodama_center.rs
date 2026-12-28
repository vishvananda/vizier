//! The printed variable soulshift reads the current Spirit count after death.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KODAMA: &str = "88188cc1-3211-4bf8-a591-613b66192695";
const SPIRIT: &str = "1bbddbd2-9c85-4a1d-87aa-0c2eb2e0fb73";
const EQUAL: &str = "e937e0f5-ca35-4dce-9f05-8f2075731628";
const LARGE: &str = "ef5ad351-6167-4e3a-a9cd-3ae22ec8d638";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const SLASH: &str = "8d98d674-6811-4d45-b22a-63792e272a2b";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn initial() -> MagicEngine {
    let pack = wire_pack(include_str!("kodama-center-sources.jsonl"));
    let mut rows = vec![
        (KODAMA, A, ZoneKind::Battlefield),
        (SPIRIT, A, ZoneKind::Battlefield),
        (SPIRIT, A, ZoneKind::Battlefield),
        (SPIRIT, B, ZoneKind::Battlefield),
        (EQUAL, A, ZoneKind::Graveyard),
        (LARGE, A, ZoneKind::Graveyard),
        (CAT, A, ZoneKind::Graveyard),
        (EQUAL, B, ZoneKind::Graveyard),
        (SLASH, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([183; 16]),
        [183; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn advance_to_target(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, MOUNTAIN, 1);
    let spell = object_in(game, Some(A), ZoneKind::Hand, SLASH);
    let source = object_in(game, None, ZoneKind::Battlefield, KODAMA);
    let MagicOutcome::Suspended(choice) =
        submit(game, id, A, MagicCommand::CastSpell { object: spell })
    else {
        panic!("Flame Slash requires a creature target");
    };
    let command = choice.choose_single(Target::Object(source)).unwrap();
    let outcome = submit(game, id, A, command);
    finish_payment(game, id, outcome);
    for _ in 0..10 {
        if game.pending_target_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "advance to soulshift target: {outcome:?}"
        );
    }
    panic!("soulshift target decision was not offered");
}

fn assert_targets(game: &MagicEngine) {
    let choice = game
        .pending_target_decision()
        .expect("soulshift target choice");
    assert_eq!(choice.authority, A);
    let legal = object_in(game, Some(A), ZoneKind::Graveyard, EQUAL);
    let too_large = object_in(game, Some(A), ZoneKind::Graveyard, LARGE);
    let nonspirit = object_in(game, Some(A), ZoneKind::Graveyard, CAT);
    let theirs = object_in(game, Some(B), ZoneKind::Graveyard, EQUAL);
    let battlefield = object_in(game, None, ZoneKind::Battlefield, SPIRIT);
    assert!(choice.choose_single(Target::Object(legal)).is_some());
    for invalid in [too_large, nonspirit, theirs, battlefield] {
        assert!(choice.choose_single(Target::Object(invalid)).is_none());
    }
}

#[test]
fn printed_kodama_variable_soulshift_survives_independent_recipient_roots() {
    let game = initial();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "kodama-center", "initial");
        let mut branch = root(&game, viewer).expect("initial independent root");
        let kodama = object_in(&branch, None, ZoneKind::Battlefield, KODAMA);
        let stats = branch.current_characteristics(kodama).unwrap();
        assert_eq!(stats.power.unwrap().get(), 3);
        assert_eq!(stats.toughness.unwrap().get(), 3);
        let mut id = 2000;
        advance_to_target(&mut branch, &mut id);
        assert_targets(&branch);
        for observer in [A, B] {
            view_roundtrip_and_root(&branch, observer, "kodama-center", "target choice");
        }
        let mut chooser = root(&branch, A).expect("target chooser independent root");
        assert_targets(&chooser);
        let mut forged_root = chooser.clone();
        let invalid = object_in(&forged_root, Some(A), ZoneKind::Graveyard, LARGE);
        let decision = forged_root.pending_target_decision().unwrap();
        let forged = MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![TargetSelection {
                group_id: decision.groups[0].id,
                targets: vec![Target::Object(invalid)],
                divisions: Vec::new(),
            }],
        };
        let before = forged_root.state().clone();
        let mut forged_id = forged_root.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut forged_root, &mut forged_id, A, forged),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(forged_root.state(), &before);
        let target = object_in(&chooser, Some(A), ZoneKind::Graveyard, EQUAL);
        let pending = chooser.pending_target_decision().unwrap();
        let command = pending.choose_single(Target::Object(target)).unwrap();
        chooser
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .expect("chooser can bind the offered target");
        let mut next = chooser.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut chooser, &mut next, A, &command),
            MagicOutcome::Committed(_)
        ));
        for _ in 0..10 {
            if chooser.pending_object_choice_decision().is_some() {
                break;
            }
            let outcome = pass(&mut chooser, &mut next);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
                ),
                "advance to soulshift return choice: {outcome:?}"
            );
        }
        chooser
            .pending_object_choice_decision()
            .expect("return choice");
        for observer in [A, B] {
            view_roundtrip_and_root(&chooser, observer, "kodama-center", "optional return");
        }
        let mut declining = root(&chooser, A).expect("declining recipient root");
        let decision = declining
            .pending_object_choice_decision()
            .expect("return choice");
        assert_eq!(decision.authority, A);
        assert!(declining.offers_optional_resolution(decision.source));
        assert_eq!(decision.candidates, vec![decision.source]);
        let command = decision.cancel();
        declining
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .expect("chooser can bind the decline");
        let mut decline_id = declining.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut declining, &mut decline_id, A, &command),
            MagicOutcome::Committed(_)
        ));
        object_in(&declining, Some(A), ZoneKind::Graveyard, EQUAL);
        object_in(&declining, Some(A), ZoneKind::Graveyard, KODAMA);
        for observer in [A, B] {
            view_roundtrip_and_root(&declining, observer, "kodama-center", "declined return");
        }
        let mut accepting = root(&chooser, A).expect("optional choice independent root");
        let decision = accepting
            .pending_object_choice_decision()
            .expect("return choice");
        assert_eq!(decision.authority, A);
        object_in(&accepting, Some(A), ZoneKind::Graveyard, EQUAL);
        assert!(accepting.offers_optional_resolution(decision.source));
        assert_eq!(decision.candidates, vec![decision.source]);
        let command = decision
            .choose(decision.source)
            .expect("offered optional return");
        accepting
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .expect("chooser can bind the return choice");
        let mut next = accepting.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut accepting, &mut next, A, &command),
            MagicOutcome::Committed(_)
        ));
        object_in(&accepting, Some(A), ZoneKind::Hand, EQUAL);
        object_in(&accepting, Some(A), ZoneKind::Graveyard, KODAMA);
        for observer in [A, B] {
            view_roundtrip_and_root(&accepting, observer, "kodama-center", "completed return");
        }
    }
}
