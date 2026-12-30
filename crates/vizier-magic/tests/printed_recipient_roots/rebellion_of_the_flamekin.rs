//! Printed clash and optional payment from independent recipient roots.
use crate::common::{
    finish_payment, issued, issued_payment, pass, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const REBELLION: &str = "0e2a283b-c06a-4b54-a627-5b4959318b1a";
const BRAWLER: &str = "819351c6-b0d6-42dc-9bd9-d1a3851aad7c";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SOURCE: &str = r#"{"id":"abd2c8cb-4852-4bde-b2cf-72ceb9b0dd3e","oracle_id":"0e2a283b-c06a-4b54-a627-5b4959318b1a","name":"Rebellion of the Flamekin","original_set_codes":[],"layout":"normal","mana_cost":"{3}{R}","type_line":"Kindred Enchantment — Elemental","oracle_text":"Whenever you clash, you may pay {1}. If you do, create a 3/1 red Elemental Shaman creature token. If you won, that token gains haste until end of turn. (This ability triggers after the clash ends.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["R"],"color_identity":["R"],"color_indicator":null,"games":["paper","mtgo"],"set":"lrw","collector_number":"188","scryfall_uri":"https://scryfall.com/card/lrw/188/rebellion-of-the-flamekin?utm_source=api","all_parts":[{"id":"abd2c8cb-4852-4bde-b2cf-72ceb9b0dd3e","component":"combo_piece","name":"Rebellion of the Flamekin","type_line":"Kindred Enchantment — Elemental","uri":"https://api.scryfall.com/cards/abd2c8cb-4852-4bde-b2cf-72ceb9b0dd3e"},{"id":"a280aee2-e15a-4625-b429-4032eae08a41","component":"token","name":"Elemental Shaman","type_line":"Token Creature — Elemental Shaman","uri":"https://api.scryfall.com/cards/a280aee2-e15a-4625-b429-4032eae08a41"}],"card_faces":[]}"#;
const CLASH_CARD: &str = r#"{"id":null,"oracle_id":"819351c6-b0d6-42dc-9bd9-d1a3851aad7c","name":"Oaken Brawler","original_set_codes":["LRW"],"layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Treefolk Warrior","oracle_text":"When this creature enters, clash with an opponent. If you win, put a +1/+1 counter on this creature. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)","power":"2","toughness":"4","loyalty":null,"defense":null,"keywords":["Clash"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"LRW","collector_number":"33","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture(a_top: &str, b_top: &str) -> (MagicEngine, u64) {
    let plains = include_str!("branch-sources.jsonl")
        .lines()
        .find(|line| line.contains(PLAINS))
        .unwrap();
    let pack = wire_pack(&[SOURCE, CLASH_CARD, plains].join("\n"));
    let mut rows = vec![
        (REBELLION, A, ZoneKind::Battlefield),
        (BRAWLER, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 5));
    for (player, top) in [(A, a_top), (B, b_top)] {
        rows.extend(std::iter::repeat_n((top, player, ZoneKind::Library), 4));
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
        MatchId([207; 16]),
        [207; 32],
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
    tap_mana(&mut game, &mut id, A, PLAINS, 4);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, BRAWLER);
    let result = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: spell },
    );
    finish_payment(&mut game, &mut id, result);
    // Keep the fifth source's mana available for Rebellion's separate payment.
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    (game, id)
}

fn await_clash(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..12 {
        if game.pending_object_group_decision().is_some() {
            return;
        }
        let result = pass(game, id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{result:?}"
        );
    }
    panic!("clash placement choice missing")
}

fn keep_top(game: &mut MagicEngine, player: PlayerId) {
    let choice = game
        .pending_object_group_decision()
        .expect("clash placement");
    assert_eq!((choice.player, choice.authority), (player, player));
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
    assert_eq!(choice.candidates.len(), 1);
    let command = choice.choose(vec![]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let result = issued(game, &mut id, player, &command);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "{result:?}"
    );
}

fn token(game: &MagicEngine) -> ObjectId {
    let flow = game.state().active_flow_context().unwrap();
    let ids = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| {
            flow.objects()
                .any(|(object, state)| object == *id && state.is_token())
        })
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    ids[0]
}

fn check_token(game: &MagicEngine, won: bool) {
    let c = game.current_characteristics(token(game)).unwrap();
    let registry = &game.card_pack().catalog().registries;
    assert_eq!(c.controller, Some(A));
    assert_eq!(c.power.unwrap().get(), 3);
    assert_eq!(c.toughness.unwrap().get(), 1);
    for subtype in ["Elemental", "Shaman"] {
        assert!(
            c.type_line
                .subtypes
                .contains(&registry.subtypes.id_for(subtype).unwrap())
        );
    }
    assert_eq!(
        c.keywords
            .contains(&registry.keywords.id_for("Haste").unwrap()),
        won
    );
}

#[test]
fn printed_rebellion_clash_result_and_payment_across_recipient_roots() {
    for (a_top, b_top, won) in [
        (BRAWLER, PLAINS, true),
        (PLAINS, BRAWLER, false),
        (PLAINS, PLAINS, false),
    ] {
        let (mut live, mut id) = fixture(a_top, b_top);
        await_clash(&mut live, &mut id);
        for viewer in [A, B] {
            view_roundtrip_and_root(&live, viewer, "Rebellion", "clash reveal");
        }
        let mut first = root(&live, A).expect("first placement root");
        keep_top(&mut first, A);
        for viewer in [A, B] {
            view_roundtrip_and_root(&first, viewer, "Rebellion", "second clash placement");
        }
        let mut second = root(&first, B).expect("second placement root");
        keep_top(&mut second, B);
        let mut next = 6000;
        for _ in 0..12 {
            if second.pending_payment().is_some() {
                break;
            }
            assert!(matches!(
                pass(&mut second, &mut next),
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
            ));
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&second, viewer, "Rebellion", "optional payment");
        }
        let mut payer = root(&second, A).expect("payment root");
        let payment = payer.pending_payment().expect("printed optional payment");
        assert_eq!((payment.player, payment.authority), (A, A));
        // AutoPay is not a recipient action: plan and bind the actual payment
        // from the payer's decoded view, including its authority and fence.
        let payment_id = payer.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(&mut payer, &payment, payment_id),
            MagicOutcome::Committed(_)
        ));
        check_token(&payer, won);
        for viewer in [A, B] {
            view_roundtrip_and_root(&payer, viewer, "Rebellion", "created token");
            let reconstructed = root(&payer, viewer).expect("final recipient root");
            check_token(&reconstructed, won);
        }
    }
}
