//! Printed Loot's exhaust payment and per-incarnation identity across recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LOOT: &str = "68c7e459-0932-4644-a3c0-9a1eae1db7a3";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const UNTAP: &str = "b795ecfd-31ac-4a2a-9679-97b088932d93";
const BOUNCE: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const SOURCE: &str = include_str!("loot-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (LOOT, A, ZoneKind::Battlefield),
        (UNTAP, A, ZoneKind::Hand),
        (BOUNCE, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).expect("printed card"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([87; 16]),
        [87; 32],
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

fn activate_damage(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let loot = object_in(game, None, ZoneKind::Battlefield, LOOT);
    let action = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: loot,
            ability_ordinal: 3,
        },
    };
    let MagicOutcome::Suspended(target) = submit(game, id, A, action) else {
        panic!("Loot damage target")
    };
    submit(
        game,
        id,
        A,
        target
            .choose_single(Target::Player(B))
            .expect("opponent target"),
    )
}

fn pay_pending(game: &mut MagicEngine, id: &mut u64) {
    let payment = game.pending_payment().expect("pending exhaust payment");
    assert_eq!(payment.player, A);
    *id = game.pending_command_id().expect("payment command").0;
    let result = submit(
        game,
        id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "exhaust payment: {result:?}"
    );
}

#[test]
fn printed_loot_paid_exhaust_reconstructs_and_resets_on_reentry() {
    let (mut game, mut id) = fixture();
    let old = object_in(&game, None, ZoneKind::Battlefield, LOOT);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let pending = activate_damage(&mut game, &mut id);
    assert!(
        matches!(pending, MagicOutcome::SuspendedPayment(_)),
        "paid exhaust must suspend: {pending:?}"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "loot", "pending-payment");
    }

    let mut branch = root(&game, A).expect("payer's independent root");
    let mut branch_id = branch.pending_command_id().expect("payment command").0;
    pay_pending(&mut branch, &mut branch_id);
    resolve(&mut branch, &mut branch_id);
    assert_eq!(branch.state().root_instance().players[&B].life.get(), 17);
    assert_eq!(
        game.state().root_instance().players[&B].life.get(),
        20,
        "independent branch must not modify live state"
    );

    pay_pending(&mut game, &mut id);
    resolve(&mut game, &mut id);
    assert_eq!(game.state().root_instance().players[&B].life.get(), 17);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "loot", "paid");
    }

    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    cast_target(&mut game, &mut id, A, UNTAP, old);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "loot", "untapped-used");
    }
    // Fund the printed {R} before the refusal so the exhaust limit, rather
    // than a missing resource, is the discriminating cause.
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let mut refused = root(&game, A).expect("used ability root");
    let used = object_in(&refused, None, ZoneKind::Battlefield, LOOT);
    let mut refused_id = 2000;
    let before = refused.state().clone();
    let result = submit(
        &mut refused,
        &mut refused_id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: used,
                ability_ordinal: 3,
            },
        },
    );
    assert!(
        matches!(result, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "used exhaust: {result:?}"
    );
    assert_eq!(refused.state(), &before, "rejected reuse preserves state");
    let live_before = game.state().clone();
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: old,
                ability_ordinal: 3,
            },
        },
    );
    assert!(
        matches!(result, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "live used exhaust: {result:?}"
    );
    assert_eq!(
        game.state(),
        &live_before,
        "live rejected reuse preserves state"
    );
    // The refusal is cached for this command ID even though state is unchanged.
    id += 1;

    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    cast_target(&mut game, &mut id, A, BOUNCE, old);
    resolve(&mut game, &mut id);
    let in_hand = object_in(&game, Some(A), ZoneKind::Hand, LOOT);
    tap_mana(&mut game, &mut id, A, FOREST, 1);
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    // The red mana used to fund the rejected branch remains in the live pool.
    tap_mana(&mut game, &mut id, A, PLAINS, 2);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: in_hand },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    let fresh = object_in(&game, None, ZoneKind::Battlefield, LOOT);
    assert_ne!(
        old, fresh,
        "return and recast must create a new incarnation"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "loot", "fresh-incarnation");
    }
    let mut fresh_root = root(&game, A).expect("fresh incarnation root");
    let mut fresh_id = 3000;
    tap_mana(&mut fresh_root, &mut fresh_id, A, MOUNTAIN, 1);
    let outcome = activate_damage(&mut fresh_root, &mut fresh_id);
    finish_payment(&mut fresh_root, &mut fresh_id, outcome);
    resolve(&mut fresh_root, &mut fresh_id);
    assert_eq!(
        fresh_root.state().root_instance().players[&B].life.get(),
        14
    );
    assert_eq!(game.state().root_instance().players[&B].life.get(), 17);

    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let outcome = activate_damage(&mut game, &mut id);
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    assert_eq!(game.state().root_instance().players[&B].life.get(), 14);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "loot", "fresh-exhaust-paid");
    }
}
