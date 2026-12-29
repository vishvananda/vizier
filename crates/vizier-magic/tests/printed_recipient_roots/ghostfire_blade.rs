//! The printed equip discount is determined from each recipient's root.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BLADE: &str = "093b1d8d-c836-4e9b-855b-4020361aa6ac";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(mana: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("ghostfire-blade-sources.jsonl"));
    let mut rows = vec![
        (BLADE, A, ZoneKind::Battlefield),
        (THOPTER, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (PLAINS, A, ZoneKind::Battlefield),
        mana,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
        MatchId([172; 16]),
        [172; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, PLAINS, mana);
    (game, id)
}

fn equip(game: &mut MagicEngine, id: &mut u64, target_oracle: &str) -> (i64, i64) {
    let blade = object_in(game, None, ZoneKind::Battlefield, BLADE);
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: blade,
                ability_ordinal: 1,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Suspended(_)),
        "equip target: {outcome:?}"
    );
    view_roundtrip_and_root(game, A, "ghostfire-blade", "pending-target");
    let mut branch = root(game, A).expect("acting pending recipient root");
    let mut branch_id = 9100;
    let observed = finish_equip(&mut branch, &mut branch_id, target_oracle);
    let expected = if target_oracle == THOPTER {
        (2, 4)
    } else {
        (4, 4)
    };
    assert_eq!(observed, expected);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: B,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = vizier_magic_wire::ViewerProjection::for_player_view(B, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(vizier_magic_wire::SemanticLocation {
                region: vizier_magic_wire::SemanticRegionHandle(
                    u64::from(player.0) * 10 + kind as u64 + 1,
                ),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(decoded, view);
    // The observer may lack the acting player's private decision. If the
    // graph reconstructs, it must not give the observer that authority.
    match root(game, B) {
        Ok(other_root) => {
            if let Some(choice) = other_root.pending_target_decision() {
                assert_ne!(choice.authority, A);
            }
        }
        Err(vizier_magic_wire::SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
    }
    finish_equip(game, id, target_oracle)
}

fn finish_equip(game: &mut MagicEngine, id: &mut u64, target_oracle: &str) -> (i64, i64) {
    let target = object_in(game, None, ZoneKind::Battlefield, target_oracle);
    let decision = game
        .pending_target_decision()
        .expect("equip target decision");
    let command = decision
        .choose_single(Target::Object(target))
        .expect("legal controlled creature");
    *id = game.pending_command_id().expect("target command").0;
    let outcome = submit(game, id, A, command);
    finish_payment(game, id, outcome);
    resolve(game, id);
    let current = game.current_characteristics(target).unwrap();
    (
        current.power.unwrap().get(),
        current.toughness.unwrap().get(),
    )
}

#[test]
fn printed_equip_cost_continues_from_both_recipient_roots() {
    for (mana, target, expected) in [(1, THOPTER, (2, 4)), (3, BEAR, (4, 4))] {
        let (mut native, mut id) = fixture(mana);
        for viewer in [A, B] {
            view_roundtrip_and_root(&native, viewer, "ghostfire-blade", "before-equip");
            let mut branch = root(&native, viewer).expect("independent recipient root");
            let mut branch_id = 7000 + u64::from(viewer.0) * 100;
            assert_eq!(equip(&mut branch, &mut branch_id, target), expected);
        }
        assert_eq!(equip(&mut native, &mut id, target), expected);
    }
}

#[test]
fn affordable_target_does_not_fund_another_target_and_forgery_rolls_back() {
    let (mut native, mut id) = fixture(1);
    let blade = object_in(&native, None, ZoneKind::Battlefield, BLADE);
    let outcome = submit(
        &mut native,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: blade,
                ability_ordinal: 1,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Suspended(_)),
        "affordable colorless target must offer equip: {outcome:?}"
    );
    view_roundtrip_and_root(&native, A, "ghostfire-blade", "mixed-targets");
    let mut actor = root(&native, A).expect("acting recipient pending target");
    let pending = actor.pending_target_decision().expect("target decision");
    let colored = object_in(&actor, None, ZoneKind::Battlefield, BEAR);
    let colorless = object_in(&actor, None, ZoneKind::Battlefield, THOPTER);
    let chosen = pending
        .choose_single(Target::Object(colored))
        .expect("colored creature is a legal target");
    assert!(pending.choose_single(Target::Object(colorless)).is_some());
    let forged = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: pending.groups[0].id,
            targets: vec![Target::Player(B)],
            divisions: Vec::new(),
        }],
    };
    let before = actor.state().clone();
    let mut id = actor.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut actor, &mut id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(actor.state(), &before, "forged target changed state");
    let mut wrong_seat = actor.clone();
    let mut wrong_id = wrong_seat.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut wrong_seat, &mut wrong_id, B, chosen.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(
        wrong_seat.state(),
        &before,
        "opponent submitted another player's target"
    );
    let mut id = actor.pending_command_id().unwrap().0;
    let outcome = submit(&mut actor, &mut id, A, chosen);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("colored target must reach its own payment question: {outcome:?}");
    };
    view_roundtrip_and_root(&actor, A, "ghostfire-blade", "colored-pending-payment");
    let payment_before = actor.state().clone();
    id = actor.pending_command_id().unwrap().0;
    let outcome = submit(
        &mut actor,
        &mut id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: vizier_magic_wire::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "the colored target must cost three: {outcome:?}"
    );
    assert_eq!(
        actor.state(),
        &payment_before,
        "failed payment changed game state"
    );
    let mut alternative = root(&native, A).expect("fresh target root");
    let mut id = alternative.pending_command_id().unwrap().0;
    assert_eq!(finish_equip(&mut alternative, &mut id, THOPTER), (2, 4));
}
