//! Printed Abaddon's life-loss threshold and cascade across recipient roots.
use crate::common::{
    PublicWait, issued, issued_payment, pass, region, view_roundtrip_and_root,
    view_roundtrip_public_wait, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ABADDON: &str = "8dedb9a7-0afa-4dff-b124-2344c170f11a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("abaddon_sources.jsonl"));
    let mut rows = vec![
        (ABADDON, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (SWORDS, B, ZoneKind::Hand),
        (PLAINS, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((CAT, player, ZoneKind::Library), 5));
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
    MagicEngine::new_puzzle(
        MatchId([160; 16]),
        [160; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Abaddon", stage);
    }
}

fn stack_len(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn life(game: &MagicEngine) -> i64 {
    game.state().root_instance().players[&B].life.get()
}

fn precombat(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..20 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("precombat main not reached");
}

fn finish_payment(game: &mut MagicEngine, id: &mut u64, out: MagicOutcome, reconstruct: bool) {
    match out {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            views(game, "payment continuation");
            let payment = if reconstruct {
                *game = root(game, payment.player).expect("payer's independent payment root");
                game.pending_payment().expect("restored payment decision")
            } else {
                payment
            };
            let pending_id = game.pending_command_id().unwrap().0;
            assert!(matches!(
                issued_payment(game, &payment, ClientCommandId(pending_id)),
                MagicOutcome::Committed(_)
            ));
            *id = pending_id + 1;
        }
        other => panic!("payment: {other:?}"),
    }
}

fn shock_opponent(game: &mut MagicEngine, id: &mut u64) {
    let shock = object_in(game, Some(A), ZoneKind::Hand, SHOCK);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: shock });
    let MagicOutcome::Suspended(_) = out else {
        panic!("Shock target: {out:?}")
    };
    views(game, "Shock target");
    *game = root(game, A).expect("Shock target authority root");
    let target = game
        .pending_target_decision()
        .expect("restored Shock target");
    *id = game.pending_command_id().unwrap().0;
    let choice = target
        .choose_single(Target::Player(B))
        .expect("opponent target");
    let out = issued(game, id, A, &choice);
    finish_payment(game, id, out, true);
    assert_eq!(
        stack_len(game),
        1,
        "no life has been lost when Shock is cast"
    );
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert_eq!(
        life(game),
        18,
        "the opponent actually lost two life this turn"
    );
}

fn cast_bear(game: &mut MagicEngine, id: &mut u64) {
    let bear = object_in(game, Some(A), ZoneKind::Hand, BEAR);
    let out = issued(game, id, A, &MagicCommand::CastSpell { object: bear });
    finish_payment(game, id, out, false);
    let stack_bear = object_in(game, None, ZoneKind::Stack, BEAR);
    assert_eq!(
        stack_bear.slot, bear.slot,
        "the hand card is the cast spell"
    );
}

fn wait_for_cascade_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_object_choice_decision().is_some() {
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "cascade: {out:?}"
        );
    }
    panic!("cascade hit choice not offered");
}

// B responds to the already-created trigger with an ordinary printed instant.
fn remove_grant(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let swords = object_in(game, Some(B), ZoneKind::Hand, SWORDS);
    let out = issued(game, id, B, &MagicCommand::CastSpell { object: swords });
    let MagicOutcome::Suspended(_) = out else {
        panic!("Swords target: {out:?}")
    };
    views(game, "removal target");
    *game = root(game, B).expect("removal target authority root");
    let target = game
        .pending_target_decision()
        .expect("restored removal target");
    let source = object_in(game, None, ZoneKind::Battlefield, ABADDON);
    let choice = target
        .choose_single(Target::Object(source))
        .expect("Abaddon is a legal target");
    *id = game.pending_command_id().unwrap().0;
    let out = issued(game, id, B, &choice);
    finish_payment(game, id, out, true);
    assert_eq!(stack_len(game), 3, "removal sits above the earned trigger");
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    object_in(game, None, ZoneKind::Exile, ABADDON);
    assert_eq!(
        stack_len(game),
        2,
        "the trigger remains after its grant leaves"
    );
    assert_eq!(life(game), 18, "the answer gains life for A, not B");
    views(game, "grant source exiled; trigger retained");
}

#[test]
fn printed_abaddon_life_loss_threshold_and_cascade_from_both_recipient_roots() {
    for enough in [false, true] {
        let mut game = fixture();
        let mut id = 1;
        precombat(&mut game, &mut id);
        assert_eq!(region(&game, A, ZoneKind::Library).len(), 5);
        assert_eq!(region(&game, B, ZoneKind::Library).len(), 5);
        if enough {
            shock_opponent(&mut game, &mut id);
        }
        assert_eq!(life(&game), if enough { 18 } else { 20 });
        views(&game, "life-loss history before cast");
        for viewer in [A, B] {
            let mut caster = root(&game, viewer).expect("life-loss independent root");
            let mut next = 1000 + u64::from(viewer.0) * 100;
            cast_bear(&mut caster, &mut next);
            assert_eq!(
                stack_len(&caster),
                if enough { 2 } else { 1 },
                "a two-mana spell cascades only after two life was lost"
            );
            views(&caster, "cast and cascade trigger");
            for stack_viewer in [A, B] {
                for remove_source in if enough {
                    vec![false, true]
                } else {
                    vec![false]
                } {
                    let mut spell = root(&caster, stack_viewer).expect("spell and trigger root");
                    let mut stack_id = 3000 + u64::from(stack_viewer.0) * 100;
                    if remove_source {
                        remove_grant(&mut spell, &mut stack_id);
                        // Both recipients reconstruct the spell and its retained trigger after departure.
                        for viewer in [A, B] {
                            let after = root(&spell, viewer).expect("retained trigger root");
                            assert_eq!(stack_len(&after), 2);
                            object_in(&after, None, ZoneKind::Exile, ABADDON);
                        }
                        spell = root(&spell, stack_viewer)
                            .expect("continue from retained trigger root");
                    }
                    if !enough {
                        for _ in 0..2 {
                            assert!(matches!(
                                pass(&mut spell, &mut stack_id),
                                MagicOutcome::Committed(_)
                            ));
                        }
                        object_in(&spell, None, ZoneKind::Battlefield, BEAR);
                        assert_eq!(life(&spell), 20);
                        assert!(spell.pending_object_choice_decision().is_none());
                        views(&spell, "insufficient threshold resolved");
                        continue;
                    }
                    wait_for_cascade_choice(&mut spell, &mut stack_id);
                    for viewer in [A, B] {
                        view_roundtrip_public_wait(
                            &spell,
                            viewer,
                            "Abaddon",
                            "cascade exile and cast choice",
                            PublicWait::Cascade,
                        );
                    }
                    let mut chooser = root(&spell, A).expect("cascade chooser root");
                    let hit = object_in(&chooser, None, ZoneKind::Exile, CAT);
                    assert_eq!(region(&chooser, A, ZoneKind::Library).len(), 4);
                    assert_eq!(region(&chooser, B, ZoneKind::Library).len(), 5);
                    let decision = chooser.pending_object_choice_decision().unwrap();
                    assert_eq!(decision.player, A);
                    assert_eq!(decision.candidates, vec![hit]);
                    let command = decision.choose(hit).expect("offered cascade cast choice");
                    let mut choice_id = chooser.pending_command_id().unwrap().0;
                    assert!(chooser.state().root_instance().players[&A].mana.is_empty());
                    let out = issued(&mut chooser, &mut choice_id, A, &command);
                    assert!(
                        matches!(out, MagicOutcome::Committed(_)),
                        "cascade hit must cast for free: {out:?}"
                    );
                    assert!(chooser.state().root_instance().players[&A].mana.is_empty());
                    assert_eq!(region(&chooser, A, ZoneKind::Library).len(), 4);
                    assert_eq!(region(&chooser, B, ZoneKind::Library).len(), 5);
                    let hit_spell = object_in(&chooser, None, ZoneKind::Stack, CAT);
                    assert_eq!(
                        hit_spell.slot, hit.slot,
                        "the selected exile card is the free spell"
                    );
                    assert_eq!(
                        stack_len(&chooser),
                        2,
                        "the one-mana spell cast from exile does not get Abaddon's cascade"
                    );
                    object_in(&chooser, None, ZoneKind::Stack, CAT);
                    views(&chooser, "cascade spell cast from exile");
                    for finish_viewer in [A, B] {
                        let mut finish =
                            root(&chooser, finish_viewer).expect("cascade continuation root");
                        let mut finish_id = 5000 + u64::from(finish_viewer.0) * 100;
                        for _ in 0..4 {
                            assert!(matches!(
                                pass(&mut finish, &mut finish_id),
                                MagicOutcome::Committed(_)
                            ));
                        }
                        object_in(&finish, None, ZoneKind::Battlefield, CAT);
                        object_in(&finish, None, ZoneKind::Battlefield, BEAR);
                        assert_eq!(life(&finish), 18);
                        views(&finish, "both spells resolved");
                        for final_viewer in [A, B] {
                            let final_root =
                                root(&finish, final_viewer).expect("resolved recipient root");
                            object_in(&final_root, None, ZoneKind::Battlefield, CAT);
                            object_in(&final_root, None, ZoneKind::Battlefield, BEAR);
                            assert_eq!(life(&final_root), 18);
                        }
                    }
                }
            }
        }
    }
}
