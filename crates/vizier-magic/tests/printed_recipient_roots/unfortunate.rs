//! Printed Spree payment and the created Mercenary survive independent roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ACCIDENT: &str = "011558f3-3c23-430e-a08b-8f91238e7971";
const FERVOR: &str = "8e0cea9c-3110-4728-9378-76849e33bb90";
const ALLY: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ENEMY: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SOURCES: &str = include_str!("unfortunate-sources.jsonl");

fn fixture(black_sources: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (ACCIDENT, A, ZoneKind::Hand),
        (FERVOR, A, ZoneKind::Battlefield),
        (ALLY, A, ZoneKind::Battlefield),
        (ENEMY, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (SWAMP, A, ZoneKind::Battlefield),
        black_sources,
    ));
    rows.extend(std::iter::repeat_n(
        (ISLAND, A, ZoneKind::Battlefield),
        4 - black_sources,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([117; 16]),
        [117; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn pool(game: &MagicEngine) -> (i64, i64) {
    let player = &game.state().root_instance().players[&A];
    let count = |kind| {
        player
            .mana
            .iter()
            .filter(|unit| unit.kind == kind)
            .map(|unit| unit.amount.get())
            .sum()
    };
    (count(ManaKind::Black), count(ManaKind::Blue))
}

fn start_modes(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, ACCIDENT);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object });
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "Spree mode prompt: {outcome:?}"
    );
}

fn select_mode(game: &mut MagicEngine, id: &mut u64, index: usize) -> MagicOutcome {
    let modes = game.pending_mode_decision().expect("Spree mode prompt");
    let selected = modes.modes[index];
    let command = modes.choose_modes(vec![selected]).expect("printed mode");
    submit(game, id, A, command)
}

fn select_enemy_if_prompted(
    game: &mut MagicEngine,
    id: &mut u64,
    outcome: MagicOutcome,
) -> MagicOutcome {
    match outcome {
        MagicOutcome::Suspended(choice) => {
            let enemy = object_in(game, None, ZoneKind::Battlefield, ENEMY);
            submit(
                game,
                id,
                A,
                choice
                    .choose_single(Target::Object(enemy))
                    .expect("creature target"),
            )
        }
        other => other,
    }
}

fn reject_unpaid(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    let outcome = match outcome {
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game
                .pending_command_id()
                .expect("pending payment command")
                .0;
            submit(
                game,
                id,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            )
        }
        other => other,
    };
    assert!(
        matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "selected black cost must fail: {outcome:?}"
    );
}

fn mercenary(game: &MagicEngine) -> ObjectId {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects()
        .find(|(_, object)| object.is_token() && matches!(&object.role, ObjectRole::Permanent(_)))
        .map(|(id, _)| id)
        .expect("created Mercenary")
}

#[test]
fn printed_spree_color_payment_and_mercenary_survive_recipient_roots() {
    // Both branches have four mana: only the second black symbol differs.
    let (mut short, mut id) = fixture(1);
    tap_mana(&mut short, &mut id, A, SWAMP, 1);
    tap_mana(&mut short, &mut id, A, ISLAND, 3);
    assert_eq!(pool(&short), (1, 3));
    start_modes(&mut short, &mut id);
    view_roundtrip_and_root(&short, A, "unfortunate", "missing-black-mode");
    let mut refused = root(&short, A).expect("payer root with mode choice");
    let mut branch_id = refused.pending_command_id().expect("mode command").0;
    let outcome = select_mode(&mut refused, &mut branch_id, 0);
    let outcome = select_enemy_if_prompted(&mut refused, &mut branch_id, outcome);
    reject_unpaid(&mut refused, &mut branch_id, outcome);
    assert_eq!(
        pool(&refused),
        (1, 3),
        "refusal pays no part of the combined cost"
    );

    let (mut paid, mut id) = fixture(2);
    tap_mana(&mut paid, &mut id, A, SWAMP, 2);
    tap_mana(&mut paid, &mut id, A, ISLAND, 2);
    assert_eq!(pool(&paid), (2, 2));
    start_modes(&mut paid, &mut id);
    let outcome = select_mode(&mut paid, &mut id, 0);
    let outcome = select_enemy_if_prompted(&mut paid, &mut id, outcome);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "selected destroy payment: {outcome:?}"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&paid, viewer, "unfortunate", "selected-destroy-payment");
    }
    let mut branch = root(&paid, A).expect("payer root with selected cost");
    let mut branch_id = branch.pending_command_id().expect("pending command").0;
    let payment = branch.pending_payment().expect("selected destroy payment");
    let outcome = submit(
        &mut branch,
        &mut branch_id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "funded payment: {outcome:?}"
    );
    resolve(&mut branch, &mut branch_id);
    object_in(&branch, Some(B), ZoneKind::Graveyard, ENEMY);
    object_in(&paid, None, ZoneKind::Battlefield, ENEMY);

    // A separate printed token-mode cast grants an immediately usable tap via Fervor.
    let (mut token_game, mut id) = fixture(1);
    tap_mana(&mut token_game, &mut id, A, SWAMP, 1);
    tap_mana(&mut token_game, &mut id, A, ISLAND, 1);
    start_modes(&mut token_game, &mut id);
    let outcome = select_mode(&mut token_game, &mut id, 1);
    finish_payment(&mut token_game, &mut id, outcome);
    resolve(&mut token_game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&token_game, viewer, "unfortunate", "mercenary-created");
    }
    let mut token_root = root(&token_game, A).expect("token controller root");
    let mut root_id = 8000;
    let token = mercenary(&token_root);
    let ally = object_in(&token_root, None, ZoneKind::Battlefield, ALLY);
    let enemy = object_in(&token_root, None, ZoneKind::Battlefield, ENEMY);
    let outcome = submit(
        &mut token_root,
        &mut root_id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: token,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("Mercenary target prompt: {outcome:?}")
    };
    assert!(
        choice.choose_single(Target::Object(enemy)).is_none(),
        "opponent creature is ineligible"
    );
    let outcome = submit(
        &mut token_root,
        &mut root_id,
        A,
        choice
            .choose_single(Target::Object(ally))
            .expect("friendly creature"),
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "token tap: {outcome:?}"
    );
    resolve(&mut token_root, &mut root_id);
    assert_eq!(
        token_root
            .current_characteristics(ally)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
    assert_eq!(
        token_game
            .current_characteristics(object_in(&token_game, None, ZoneKind::Battlefield, ALLY))
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
}
