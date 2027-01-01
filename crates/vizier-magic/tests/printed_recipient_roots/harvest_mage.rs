//! The activation uses the stack. The land tap, much later, names the color.
use crate::common::{
    advance_quietly, issued, issued_payment, issued_payment_with_picks, pass, submit,
    view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, decode_checkpoint_bytes, encode_checkpoint_bytes,
};

const SOURCE: &str = include_str!("harvest_mage.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MAGE: &str = "6f82b01d-8975-42a1-87e2-99782272bbea";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const RITUAL: &str = "53f7c868-b03e-4fc2-8dcf-a75bbfa3272b";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const TOMB: &str = "23467047-6dba-4498-b783-1ebc4f74b8c2";

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let cards = [
        (MAGE, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (TOMB, A, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
        (RITUAL, A, ZoneKind::Hand),
        (BEARS, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Library),
        (FOREST, B, ZoneKind::Library),
    ]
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
    MagicEngine::new_puzzle(
        MatchId([89; 16]),
        [89; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn tap(game: &MagicEngine, oracle: &str, kind: Option<ManaKind>) -> MagicCommand {
    MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, oracle),
            ability_ordinal: 0,
            mana_kind: kind.map(Into::into),
            sacrifice: None,
            counters_removed: None,
        },
    }
}

fn pool(game: &MagicEngine, player: PlayerId) -> Vec<(ManaKind, i64)> {
    game.state().active_instance().players[&player]
        .mana
        .iter()
        .map(|unit| (unit.kind, unit.amount.get()))
        .collect()
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, MAGE);
    let discard = object_in(game, Some(A), ZoneKind::Hand, BEARS);
    let activate = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let MagicOutcome::SuspendedPayment(payment) = issued(game, id, A, &activate) else {
        panic!("the mage requires green mana and a discard")
    };
    for seat in [A, B] {
        view_roundtrip_and_root(game, seat, "Harvest Mage", "green and discard payment");
    }
    let pending = game.pending_command_id().unwrap();
    issued_payment_with_picks(game, &payment, pending, &[discard]);
    *id = pending.0 + 1;
    object_in(game, Some(A), ZoneKind::Graveyard, BEARS);
    assert!(pool(game, A).is_empty());
    for seat in [A, B] {
        let mut before = root(game, seat).unwrap();
        let early = tap(&before, ISLAND, Some(ManaKind::Black));
        assert!(matches!(
            submit(&mut before, &mut 101, A, early),
            MagicOutcome::Rejected(_)
        ));
    }
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

#[test]
fn paid_activation_allows_independent_color_elections_by_its_controller() {
    let game = fixture();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 1;
        resolve(&mut copy, &mut id);
        let checkpoint = encode_checkpoint_bytes(&copy);
        let restored = decode_checkpoint_bytes(&checkpoint, copy.card_pack().clone()).unwrap();
        for seat in [A, B] {
            let mut after = root(&restored, seat).unwrap();
            for invalid in [None, Some(ManaKind::Colorless)] {
                let command = tap(&after, ISLAND, invalid);
                let mut rejected = after.clone();
                assert!(matches!(
                    submit(&mut rejected, &mut 100, A, command),
                    MagicOutcome::Rejected(_)
                ));
                assert_eq!(rejected.state(), after.state());
            }
            let mut id = 100;
            for (land, kind) in [(ISLAND, ManaKind::Red), (TOMB, ManaKind::White)] {
                let command = tap(&after, land, Some(kind));
                assert!(matches!(
                    issued(&mut after, &mut id, A, &command),
                    MagicOutcome::Committed(_)
                ));
            }
            assert_eq!(pool(&after, A), [(ManaKind::Red, 1), (ManaKind::White, 1)]);
            assert_eq!(after.state().active_instance().players[&A].life.get(), 18);
            assert!(matches!(
                pass(&mut after, &mut id),
                MagicOutcome::Committed(_)
            ));
            let command = tap(&after, MOUNTAIN, None);
            assert!(matches!(
                issued(&mut after, &mut id, B, &command),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(pool(&after, B), [(ManaKind::Red, 1)]);
        }
    }
}

#[test]
fn recipient_plans_black_and_the_choice_expires_at_cleanup() {
    let mut game = fixture();
    let mut id = 1;
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let command = MagicCommand::CastSpell {
            object: object_in(&copy, Some(A), ZoneKind::Hand, RITUAL),
        };
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut copy, &mut 100, A, &command)
        else {
            panic!("expected to pay black")
        };
        for seat in [A, B] {
            view_roundtrip_and_root(&copy, seat, "Harvest Mage", "black payment");
        }
        let pending = copy.pending_command_id().unwrap();
        issued_payment(&mut copy, &payment, pending);
        let mut id = pending.0 + 1;
        for _ in 0..2 {
            assert!(matches!(
                pass(&mut copy, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
        assert_eq!(pool(&copy, A), [(ManaKind::Black, 3)]);
    }
    for _ in 0..40 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .normal_turn_player
            == B
        {
            break;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .normal_turn_player,
        B
    );
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let command = tap(&copy, ISLAND, None);
        assert!(matches!(
            issued(&mut copy, &mut 100, A, &command),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(pool(&copy, A), [(ManaKind::Blue, 1)]);
    }
}
