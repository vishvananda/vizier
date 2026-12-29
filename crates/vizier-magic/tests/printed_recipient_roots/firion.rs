//! Printed Firion Equipment-copy and equip continuation across recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    ViewerProjection,
};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FIRION: &str = "df42c768-34ca-4ebf-8f66-eaccf7261f70";
const SWORD: &str = "e842a4e5-ea0b-43ae-9ed8-93e30f4e7b8a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PROCESSION: &str = "7246d45b-2185-4cdd-981b-5419b7d52bce";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
fn fixture(hidden: &str, doubled: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("firion-sources.jsonl"));
    let mut rows = vec![
        (FIRION, A, ZoneKind::Battlefield),
        (SWORD, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    rows.push((hidden, B, ZoneKind::Hand));
    if doubled {
        rows.push((PROCESSION, A, ZoneKind::Battlefield));
    }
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
        MatchId([173; 16]),
        [173; 32],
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
    (game, id)
}
#[test]
fn printed_firion_equipment_copy_recipient_roots() {
    let (mut game, mut id) = fixture(MOUNTAIN, false);
    let sword = object_in(&game, Some(A), ZoneKind::Hand, SWORD);
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: sword },
    );
    finish_payment(&mut game, &mut id, result);
    resolve(&mut game, &mut id);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Firion", "Equipment copy created");
        let mut branch = root(&game, viewer).expect("independent recipient root");
        let token = branch
            .state()
            .active_objects()
            .find(|(_, obj)| obj.is_token())
            .expect("copied Equipment")
            .0;
        let own = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
        let command = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: token,
                ability_ordinal: 1,
            },
        };
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let issued = branch
            .player_view_action_for_command(&mut projection, A, &command)
            .expect("discounted equip offer");
        let issued = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&issued),
        )
        .unwrap();
        let mut bid = 1000 + u64::from(viewer.0);
        assert!(
            branch
                .player_view_dispatch(
                    &mut ViewerProjection::for_player_view(B, 7),
                    &issued,
                    ActorId(102),
                    ClientCommandId(bid)
                )
                .is_err()
        );
        let (meta, bound) = branch
            .player_view_dispatch(&mut projection, &issued, ActorId(101), ClientCommandId(bid))
            .unwrap();
        assert_eq!(bound, command);
        let MagicOutcome::Suspended(choice) = branch.submit(meta, bound) else {
            panic!("equip target choice")
        };
        let wrong = branch
            .state()
            .active_objects()
            .find(|(object, _)| {
                branch
                    .current_characteristics(*object)
                    .ok()
                    .and_then(|c| c.controller)
                    == Some(B)
            })
            .expect("opposing creature")
            .0;
        assert!(choice.choose_single(Target::Object(wrong)).is_none());
        let forged = MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![vizier_magic_wire::TargetSelection {
                group_id: choice.groups[0].id,
                targets: vec![Target::Object(wrong)],
                divisions: vec![],
            }],
        };
        let mut rejected = branch.clone();
        let before = rejected.state().clone();
        let mut rejected_id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut rejected_id, A, forged),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(rejected.state(), &before);
        let choice = choice
            .choose_single(Target::Object(own))
            .expect("own creature target");
        bid = branch.pending_command_id().unwrap().0;
        let mut target_projection = ViewerProjection::for_player_view(A, 7);
        let action = branch
            .player_view_action_for_command(&mut target_projection, A, &choice)
            .expect("target capability");
        let mut substituted = action.clone();
        substituted.kind = vizier_magic_wire::SimulationActionKind::ChooseTarget(
            vizier_magic_wire::SimulationTarget::Player(B),
        );
        let substituted = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&substituted),
        )
        .unwrap();
        let mut trial = branch.clone();
        let before = trial.state().clone();
        if let Ok((meta, command)) = trial.player_view_dispatch(
            &mut target_projection,
            &substituted,
            ActorId(101),
            ClientCommandId(bid),
        ) {
            assert!(matches!(
                trial.submit(meta, command),
                MagicOutcome::Rejected(_)
            ));
        }
        assert_eq!(trial.state(), &before);
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        let (meta, command) = branch
            .player_view_dispatch(
                &mut target_projection,
                &action,
                ActorId(101),
                ClientCommandId(bid),
            )
            .unwrap();
        assert_eq!(command, choice);
        let result = branch.submit(meta, command);
        if matches!(result, MagicOutcome::Committed(_)) {
            bid += 1;
        }
        finish_payment(&mut branch, &mut bid, result);
        // The zero-cost equip activation remains legal on the same source;
        // its still-live object handle is not a single-use decision. The
        // target-selection action, however, belongs to the closed prompt.
        let before = branch.state().clone();
        assert!(
            branch
                .player_view_dispatch(
                    &mut target_projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(bid),
                )
                .is_err(),
            "consumed target decision must not bind again"
        );
        assert_eq!(
            branch.state(),
            &before,
            "stale target dispatch must not mutate state"
        );
        resolve(&mut branch, &mut bid);
        assert_eq!(
            branch
                .current_characteristics(own)
                .unwrap()
                .power
                .unwrap()
                .get(),
            3
        );
        view_roundtrip_and_root(&branch, viewer, "Firion", "discounted copy equipped");
        followup::continue_to_next_upkeep(&mut branch, &mut bid);
        assert_eq!(followup::token_count(&branch), 0);
        assert_eq!(
            branch
                .current_characteristics(own)
                .unwrap()
                .power
                .unwrap()
                .get(),
            2
        );
        view_roundtrip_and_root(&branch, viewer, "Firion", "upkeep sacrifice completed");
    }
}

#[path = "firion_followup.rs"]
mod followup;
