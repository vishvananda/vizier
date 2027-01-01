//! A step observes an attachment and its controller. Each resulting
//! movement of the Aura has its own observer and stack resolution.
use crate::common::{advance_quietly, issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, StepKind, ZoneKind};
use vizier_magic_wire::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSubject,
    PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AURA: &str = "151388a4-a24b-4089-a323-e7c1d5e6490a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const CONTROL: &str = "cd0d7141-46d2-4aa3-bc77-6b3b4513803e";
const DISENCHANT: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const UNSUMMON: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const CREMATE: &str = "c6a2e410-b182-48d1-aeb2-bc8de27e9cd2";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture(
    pack: &CardPack,
    mana: usize,
    borrowed: bool,
    response: Option<(&str, &str, usize)>,
) -> MagicEngine {
    let card = |oracle: &str, owner, zone, attached_to| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    };
    let permanent = |oracle: &str, owner| card(oracle, owner, ZoneKind::Battlefield, None);
    let mut cards = vec![
        permanent(BEAR, if borrowed { A } else { B }),
        card(AURA, A, ZoneKind::Battlefield, Some(0)),
        permanent(MEMNITE, B),
    ];
    if borrowed {
        cards.push(card(CONTROL, B, ZoneKind::Battlefield, Some(0)));
    }
    cards.extend((0..mana).map(|_| permanent(FOREST, B)));
    if let Some((spell, land, count)) = response {
        cards.push(card(spell, B, ZoneKind::Hand, None));
        cards.extend((0..count).map(|_| permanent(land, B)));
    }
    for player in [A, B] {
        cards.extend((0..3).map(|_| card(FOREST, player, ZoneKind::Library, None)));
    }
    MagicEngine::new_puzzle(
        MatchId([127; 16]),
        [127; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn field(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn stack_size(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn upkeep(mut game: MagicEngine) -> MagicEngine {
    let mut id = 1;
    for _ in 0..48 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == B && turn.step == Some(StepKind::Upkeep) {
            assert_eq!(stack_size(&game), 1);
            let bear = field(&game, BEAR);
            assert_eq!(
                game.current_characteristics(bear).unwrap().controller,
                Some(B)
            );
            return game;
        }
        let outcome = advance_quietly(&mut game, &mut id);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("expected a trigger on B's upkeep")
}

fn suspend(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    let MagicOutcome::SuspendedPayment(offer) = &outcome else {
        panic!("upkeep payment: {outcome:?}")
    };
    assert_eq!((offer.player, offer.authority), (B, B));
    assert!(matches!(
        offer.subject,
        PaymentSubject::ResolutionAbility(_)
    ));
    assert!(offer.cancelable);
    assert!(offer.sacrifices.is_empty());
    assert!(matches!(
        root_with_graph(game, A, |graph| {
            assert!(graph.pending);
            assert!(graph.pending_payment.is_none());
            assert_eq!(graph.decision_control.unwrap().authority, B);
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

// Every answer comes from a fresh wire root of the payer. The waiting
// recipient sees the decision authority and cannot answer the offer.
fn answer(wait: &MagicEngine, pay: bool) -> MagicEngine {
    let mut game = root(wait, B).unwrap();
    let offer = game.pending_payment().unwrap();
    assert_eq!((offer.player, offer.authority), (B, B));
    let pending = game.pending_command_id().unwrap();
    let mut id = pending.0;
    let cancel = MagicCommand::ChoosePayment {
        decision_id: offer.id,
        decision_revision: offer.expected_revision,
        choice: ManaPaymentChoice::Cancel,
    };
    let before = game.state().canonical_hash();
    assert!(matches!(
        submit(&mut game, &mut id, A, cancel.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    assert_eq!(game.pending_payment().unwrap().id, offer.id);
    let outcome = if pay {
        issued_payment(&mut game, &offer, pending)
    } else {
        issued(&mut game, &mut id, B, &cancel)
    };
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(game.pending_payment().is_none());
    field(&game, MEMNITE);
    game
}

fn check_return(game: &MagicEngine, depth: usize) {
    for viewer in [A, B] {
        let mut copy = root(game, viewer).unwrap();
        assert_eq!(stack_size(&copy), depth);
        object_in(&copy, Some(A), ZoneKind::Graveyard, AURA);
        let mut id = 500;
        resolve(&mut copy, &mut id);
        assert_eq!(stack_size(&copy), depth - 1);
        object_in(&copy, Some(A), ZoneKind::Hand, AURA);
        for recipient in [A, B] {
            let restored = root(&copy, recipient).unwrap();
            object_in(&restored, Some(A), ZoneKind::Hand, AURA);
        }
    }
}

#[test]
fn both_roots_keep_the_offer_and_resolve_the_separate_return() {
    let pack = wire_pack(include_str!("slow_motion.jsonl"));
    let initial = fixture(&pack, 2, false, None);
    for viewer in [A, B] {
        let start = root(&initial, viewer).unwrap();
        let mut game = upkeep(start);
        let mut id = 100;
        suspend(&mut game, &mut id);
        let paid = answer(&game, true);
        for recipient in [A, B] {
            let copy = root(&paid, recipient).unwrap();
            assert_eq!(stack_size(&copy), 0);
            field(&copy, AURA);
            field(&copy, BEAR);
            let flow = copy.state().active_flow_context().unwrap();
            assert_eq!(
                flow.objects()
                    .filter(
                        |(_, state)| matches!(&state.role, ObjectRole::Permanent(p) if p.tapped)
                    )
                    .count(),
                2
            );
        }
        let declined = answer(&game, false);
        object_in(&declined, Some(B), ZoneKind::Graveyard, BEAR);
        check_return(&declined, 1);
    }
}

#[test]
fn an_unpayable_offer_rejects_payment_and_still_allows_decline() {
    let pack = wire_pack(include_str!("slow_motion.jsonl"));
    let game = upkeep(fixture(&pack, 1, false, None));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 100;
        suspend(&mut copy, &mut id);
        let offer = copy.pending_payment().unwrap();
        let before = copy.state().canonical_hash();
        let outcome = submit(
            &mut copy,
            &mut id,
            B,
            MagicCommand::ChoosePayment {
                decision_id: offer.id,
                decision_revision: offer.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
        assert_eq!(copy.state().canonical_hash(), before);
        let declined = answer(&copy, false);
        object_in(&declined, Some(B), ZoneKind::Graveyard, BEAR);
        check_return(&declined, 1);
    }
}

#[test]
fn a_control_change_keeps_the_payer_but_prevents_sacrifice() {
    let pack = wire_pack(include_str!("slow_motion.jsonl"));
    let game = upkeep(fixture(&pack, 2, true, Some((DISENCHANT, PLAINS, 2))));
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 100;
        let control = field(&copy, CONTROL);
        tap_mana(&mut copy, &mut id, B, PLAINS, 2);
        cast_target(&mut copy, &mut id, B, DISENCHANT, control);
        resolve(&mut copy, &mut id);
        let bear = field(&copy, BEAR);
        assert_eq!(
            copy.current_characteristics(bear).unwrap().controller,
            Some(A)
        );
        suspend(&mut copy, &mut id);
        let declined = answer(&copy, false);
        assert_eq!(stack_size(&declined), 0);
        for recipient in [A, B] {
            let restored = root(&declined, recipient).unwrap();
            field(&restored, AURA);
            let bear = field(&restored, BEAR);
            assert_eq!(
                restored.current_characteristics(bear).unwrap().controller,
                Some(A)
            );
        }
    }
}

#[test]
fn losing_the_source_or_host_does_not_erase_the_upkeep_trigger() {
    let pack = wire_pack(include_str!("slow_motion.jsonl"));
    for (spell, land, count, target) in [(DISENCHANT, PLAINS, 2, AURA), (UNSUMMON, ISLAND, 1, BEAR)]
    {
        let game = upkeep(fixture(&pack, 2, false, Some((spell, land, count))));
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut id = 100;
            let object = field(&copy, target);
            tap_mana(&mut copy, &mut id, B, land, count);
            cast_target(&mut copy, &mut id, B, spell, object);
            resolve(&mut copy, &mut id);
            check_return(&copy, 2);
            resolve(&mut copy, &mut id);
            suspend(&mut copy, &mut id);
            let declined = answer(&copy, false);
            let zone = if target == BEAR {
                ZoneKind::Hand
            } else {
                ZoneKind::Graveyard
            };
            for recipient in [A, B] {
                let restored = root(&declined, recipient).unwrap();
                assert_eq!(stack_size(&restored), 0);
                object_in(&restored, Some(A), ZoneKind::Hand, AURA);
                object_in(&restored, Some(B), zone, BEAR);
                field(&restored, MEMNITE);
            }
        }
    }
}

#[test]
fn the_return_requires_the_auras_original_graveyard_successor() {
    let pack = wire_pack(include_str!("slow_motion.jsonl"));
    let mut game = upkeep(fixture(&pack, 0, false, Some((CREMATE, SWAMP, 1))));
    let mut id = 100;
    suspend(&mut game, &mut id);
    let declined = answer(&game, false);
    for viewer in [A, B] {
        let mut copy = root(&declined, viewer).unwrap();
        let mut id = 100;
        let aura = object_in(&copy, Some(A), ZoneKind::Graveyard, AURA);
        tap_mana(&mut copy, &mut id, B, SWAMP, 1);
        cast_target(&mut copy, &mut id, B, CREMATE, aura);
        resolve(&mut copy, &mut id);
        assert_eq!(stack_size(&copy), 1);
        object_in(&copy, None, ZoneKind::Exile, AURA);
        resolve(&mut copy, &mut id);
        for recipient in [A, B] {
            let restored = root(&copy, recipient).unwrap();
            assert_eq!(stack_size(&restored), 0);
            object_in(&restored, None, ZoneKind::Exile, AURA);
        }
    }
}
