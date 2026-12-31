//! Printed craft payments and the two ways Market Gnome can trigger.
use crate::common::{
    issued, issued_payment, issued_payment_with_picks, pass, region, view_roundtrip_and_root,
    wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const GNOME: &str = "12fa17b2-158e-4d53-897f-81111f912b00";
const BLADE: &str = "883a4180-9ede-4249-a4b8-3a29c998fb63";
const CITY: &str = "043192d8-6077-46c3-b43f-b7caf6762869";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(origin: ZoneKind) -> (MagicEngine, u64) {
    use ZoneKind::{Battlefield, Hand, Library};
    let pack = wire_pack(include_str!("market_gnome.jsonl"));
    let mut rows = vec![
        (GNOME, A, origin),
        (BLADE, A, Hand),
        (CITY, A, Battlefield),
        (MOUNTAIN, A, Battlefield),
        (PLAINS, A, Battlefield),
        (BEAR, B, Battlefield),
        (BEAR, B, Battlefield),
        (BOLT, A, Hand),
        (SWORDS, A, Hand),
    ];
    rows.extend([(SWAMP, A, Battlefield); 7]);
    for player in [A, B] {
        rows.extend([(BEAR, player, Library); 4]);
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
        MatchId([75; 16]),
        [75; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            assert_eq!(stack(&game), 0, "opening stack");
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    // Cast the Blade and settle its entry trigger. Leave an opposing
    // creature in play to check the controller restriction on payment.
    tap_mana(&mut game, &mut id, A, SWAMP, 2);
    let blade = object_in(&game, Some(A), Hand, BLADE);
    let cast = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: blade },
    );
    crate::common::finish_payment(&mut game, &mut id, cast);
    resolve(&mut game, &mut id);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    assert!(matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
    ));
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!((pending.player, pending.candidates.len()), (B, 2));
    let command = pending.choose(vec![pending.candidates[0]]).unwrap();
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, B, &command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(stack(&game), 0);
    (game, id)
}

fn resources(game: &MagicEngine, player: PlayerId) -> (i64, usize) {
    let context = game.state().active_flow_context().unwrap();
    (
        context.instance().players[&player].life.get(),
        region(game, player, ZoneKind::Hand).len(),
    )
}

fn stack(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn pay_exile(game: &mut MagicEngine, id: &mut u64, host: &str, ordinal: u32, origin: ZoneKind) {
    let source = object_in(game, None, ZoneKind::Battlefield, host);
    let outcome = issued(
        game,
        id,
        A,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
    view_roundtrip_and_root(game, B, "market-gnome", "choose material");
    *game = root(game, A).unwrap();
    let payment = game.pending_payment().unwrap();
    assert_eq!((payment.player, payment.authority), (A, A));
    let owner = (origin == ZoneKind::Graveyard).then_some(A);
    let material = object_in(game, owner, origin, GNOME);
    assert!(payment.sacrifices.contains(&material));
    assert!(
        !payment
            .sacrifices
            .contains(&object_in(game, None, ZoneKind::Battlefield, BEAR))
    );
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment_with_picks(game, &payment, command, &[material]),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
    object_in(game, None, ZoneKind::Exile, GNOME);
}

#[test]
fn craft_uses_the_battlefield_departure_and_resolves_after_the_trigger() {
    for origin in [ZoneKind::Battlefield, ZoneKind::Graveyard] {
        let (mut game, mut id) = fixture(origin);
        tap_mana(&mut game, &mut id, A, SWAMP, 5);
        let (life, hand) = resources(&game, A);
        let opponent = resources(&game, B);
        pay_exile(&mut game, &mut id, BLADE, 1, origin);
        let draws = usize::from(origin == ZoneKind::Battlefield);
        assert_eq!(stack(&game), 1 + draws);
        for viewer in [A, B] {
            let mut resumed = root(&game, viewer).unwrap();
            let mut next = id;
            assert_eq!(resources(&resumed, A), (life, hand));
            if draws == 1 {
                resolve(&mut resumed, &mut next);
            }
            assert_eq!(stack(&resumed), 1);
            object_in(&resumed, None, ZoneKind::Exile, BLADE);
            let expected = (life + i64::from(draws == 1), hand + draws);
            assert_eq!(resources(&resumed, A), expected);
            resolve(&mut resumed, &mut next);
            assert_eq!(stack(&resumed), 0);
            assert_eq!(resources(&resumed, A), expected);
            assert_eq!(resources(&resumed, B), opponent);
            object_in(&resumed, None, ZoneKind::Exile, GNOME);
            let returned = object_in(&resumed, None, ZoneKind::Battlefield, BLADE);
            let pack = resumed.card_pack();
            let back = pack
                .catalog()
                .card(pack.id_for_oracle(BLADE).unwrap())
                .unwrap()
                .faces[1];
            assert_eq!(
                resumed.current_characteristics(returned).unwrap().name,
                pack.catalog().face(back).unwrap().name
            );
            view_roundtrip_and_root(&resumed, viewer, "market-gnome", "after craft");
        }
    }
}

#[test]
fn ordinary_exile_as_an_activation_cost_does_not_trigger() {
    let (mut game, mut id) = fixture(ZoneKind::Battlefield);
    let before = resources(&game, A);
    pay_exile(&mut game, &mut id, CITY, 0, ZoneKind::Battlefield);
    for viewer in [A, B] {
        let mut resumed = root(&game, viewer).unwrap();
        assert_eq!(stack(&resumed), 1);
        let mut next = id;
        resolve(&mut resumed, &mut next);
        assert_eq!(stack(&resumed), 0);
        assert_eq!(resources(&resumed, A), before);
    }
}

#[test]
fn lethal_damage_triggers_but_ordinary_exile_does_not() {
    for (spell, land) in [(BOLT, MOUNTAIN), (SWORDS, PLAINS)] {
        let (mut game, mut id) = fixture(ZoneKind::Battlefield);
        tap_mana(&mut game, &mut id, A, land, 1);
        let target = object_in(&game, None, ZoneKind::Battlefield, GNOME);
        let object = object_in(&game, Some(A), ZoneKind::Hand, spell);
        let MagicOutcome::Suspended(choice) =
            issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
        else {
            panic!("expected target choice");
        };
        let selection = choice.choose_single(Target::Object(target)).unwrap();
        id = game.pending_command_id().unwrap().0;
        let outcome = issued(&mut game, &mut id, A, &selection);
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            let command = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut game, &payment, command),
                MagicOutcome::Committed(_)
            ));
            id = command.0 + 1;
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
        }
        let (life, hand) = resources(&game, A);
        let opponent = resources(&game, B);
        resolve(&mut game, &mut id);
        for viewer in [A, B] {
            let mut resumed = root(&game, viewer).unwrap();
            assert_eq!(resources(&resumed, A), (life, hand));
            if spell == BOLT {
                object_in(&resumed, Some(A), ZoneKind::Graveyard, GNOME);
                assert_eq!(stack(&resumed), 1);
                let mut next = id;
                resolve(&mut resumed, &mut next);
                assert_eq!(resources(&resumed, A), (life + 1, hand + 1));
            } else {
                object_in(&resumed, None, ZoneKind::Exile, GNOME);
            }
            assert_eq!(stack(&resumed), 0);
            assert_eq!(resources(&resumed, B), opponent);
        }
    }
}
