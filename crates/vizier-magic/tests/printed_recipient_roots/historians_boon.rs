//! Entry and final-chapter triggers through serialized independent roots.
use crate::common::{advance_quietly, issued, issued_payment, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_content_magic::{CounterKind, ManaColor, TriggerEventKind};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, counter_kind_id,
};

const SOURCE: &str = include_str!("historians_boon.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BOON: &str = "ce1e6ae2-78c1-4bc6-bb73-bb025dd67a90";
const HISTORY: &str = "c15bb7eb-aaaa-4468-9641-8f706d6137e8";
const EVENING: &str = "c56ea5ce-c8de-46c2-a8dd-bdd41467a28c";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(
    boon_owner: PlayerId,
    saga_owner: Option<PlayerId>,
    copies: usize,
    enchant_tokens: bool,
) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    // Puzzle setup has no retained player command for an entry-trigger
    // order. Cast the enchantments in play so every choice can resume.
    let mut rows = vec![(BOON, boon_owner, ZoneKind::Hand); copies];
    if enchant_tokens {
        rows.push((EVENING, A, ZoneKind::Battlefield));
    }
    if let Some(owner) = saga_owner {
        rows.push((HISTORY, owner, ZoneKind::Hand));
    }
    for owner in [A, B] {
        let plains = usize::from(owner == boon_owner) * copies * 4
            + usize::from(Some(owner) == saga_owner) * 3;
        rows.extend(std::iter::repeat_n(
            (PLAINS, owner, ZoneKind::Battlefield),
            plains,
        ));
    }
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, owner, ZoneKind::Library), 12));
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
        MatchId([75; 16]),
        [75; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn tokens(game: &MagicEngine, subtype: &str) -> Vec<ObjectId> {
    let subtype = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(subtype)
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| {
            game.state().active_object(*id).unwrap().is_token()
                && game
                    .current_characteristics(*id)
                    .unwrap()
                    .type_line
                    .subtypes
                    .contains(&subtype)
        })
        .collect()
}

fn check_token(
    game: &MagicEngine,
    token: ObjectId,
    controller: PlayerId,
    subtype: &str,
    size: i64,
    keywords: &[&str],
) {
    let registries = &game.card_pack().catalog().registries;
    let current = game.current_characteristics(token).unwrap();
    assert_eq!(current.controller, Some(controller));
    assert_eq!(current.colors.bits(), ManaColor::White.runtime_bit());
    assert_eq!(current.power.unwrap().get(), size);
    assert_eq!(current.toughness.unwrap().get(), size);
    assert!(
        current
            .type_line
            .card_types
            .contains(&registries.card_types.id_for("Creature").unwrap())
    );
    assert!(
        current
            .type_line
            .subtypes
            .contains(&registries.subtypes.id_for(subtype).unwrap())
    );
    if subtype == "Angel" {
        assert_eq!(current.type_line.card_types.len(), 1);
        assert_eq!(current.type_line.subtypes.len(), 1);
        assert!(current.type_line.supertypes.is_empty());
    }
    assert_eq!(current.keywords.len(), keywords.len());
    for keyword in keywords {
        assert!(
            current
                .keywords
                .contains(&registries.keywords.id_for(keyword).unwrap())
        );
    }
}

fn stack_size(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn advance(game: &mut MagicEngine, id: &mut u64) {
    assert!(game.pending_trigger_order_decision().is_none());
    let outcome = advance_quietly(game, id);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn cast(game: &mut MagicEngine, id: &mut u64, player: PlayerId, oracle: &str, mana: usize) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && matches!(flow.flow().priority, PriorityState::Window { holder, .. } if holder == player)
            && stack_size(game) == 0
        {
            tap_mana(game, id, player, PLAINS, mana);
            *game = root(game, player).expect("casting controller root");
            let object = object_in(game, Some(player), ZoneKind::Hand, oracle);
            match issued(game, id, player, &MagicCommand::CastSpell { object }) {
                MagicOutcome::Committed(_) => {}
                MagicOutcome::SuspendedPayment(payment) => {
                    let pending = game.pending_command_id().unwrap();
                    assert!(matches!(
                        issued_payment(game, &payment, pending),
                        MagicOutcome::Committed(_)
                    ));
                    *id = pending.0 + 1;
                }
                outcome => panic!("casting {oracle}: {outcome:?}"),
            }
            assert_eq!(stack_size(game), 1);
            return;
        }
        advance(game, id);
    }
    panic!("main phase for {player:?} not reached");
}

#[track_caller]
fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        let PriorityState::Window { holder, .. } =
            game.state().active_flow_context().unwrap().flow().priority
        else {
            panic!("priority")
        };
        let outcome = issued(game, id, holder, &MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

#[track_caller]
fn order_triggers(game: &mut MagicEngine, player: PlayerId, expected: usize) {
    if expected == 1 {
        assert!(game.pending_trigger_order_decision().is_none());
    } else {
        let order = game
            .pending_trigger_order_decision()
            .expect("trigger order");
        assert_eq!((order.player, order.authority), (player, player));
        assert_eq!(order.candidates.len(), expected);
        let flow = game.state().active_flow_context().unwrap();
        let mut candidates = order.candidates.clone();
        // Orders are bottom to top. Leave chapter III below the observers.
        candidates.sort_by_key(|candidate| {
            let pending = flow
                .flow()
                .pending_triggers
                .iter()
                .find(|trigger| trigger.id == *candidate)
                .unwrap();
            assert_eq!(pending.controller, player);
            let vizier_magic_wire::state::PendingTriggerOrigin::Card { ability, .. } =
                &pending.origin
            else {
                panic!("expected a printed trigger")
            };
            !game
                .card_pack()
                .catalog()
                .ability(*ability)
                .and_then(|definition| definition.trigger.as_ref())
                .is_some_and(|trigger| trigger.observes(TriggerEventKind::SagaChapter(3)))
        });
        let command = order.choose(candidates).expect("complete order");
        // Resume the pass that opened the decision, even when the chooser
        // was not the last player to pass. The next fresh ID is unchanged.
        let mut pending = game.pending_command_id().unwrap().0;
        let outcome = issued(game, &mut pending, order.authority, &command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(stack_size(game), expected);
}

fn finish_entry(game: &mut MagicEngine, id: &mut u64, player: PlayerId, expected: usize) {
    resolve(game, id);
    order_triggers(game, player, expected);
    for _ in 0..expected {
        resolve(game, id);
    }
    assert!(game.pending_trigger_order_decision().is_none());
    assert_eq!(stack_size(game), 0);
}

#[test]
fn printed_historians_boon_self_entry_from_each_recipient_root() {
    for controller in [A, B] {
        let mut branch = fixture(controller, None, 1, false);
        let mut id = 1;
        cast(&mut branch, &mut id, controller, BOON, 4);
        for viewer in [A, B] {
            let mut copy = root(&branch, viewer).expect("serialized root after cast");
            let mut next = id;
            finish_entry(&mut copy, &mut next, controller, 1);
            let soldiers = tokens(&copy, "Soldier");
            assert_eq!(soldiers.len(), 1);
            check_token(&copy, soldiers[0], controller, "Soldier", 1, &[]);
            for viewer in [A, B] {
                let final_root = root(&copy, viewer).expect("final root");
                assert_eq!(tokens(&final_root, "Soldier").len(), 1);
            }
        }
    }
}

fn lore(game: &MagicEngine, saga: ObjectId) -> i64 {
    game.state()
        .active_object(saga)
        .and_then(|state| state.counters.get(&counter_kind_id(CounterKind::Lore)))
        .map_or(0, |counter| counter.get())
}

fn final_chapter_on_stack(game: &MagicEngine) -> bool {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .iter()
        .any(|id| {
            let state = game.state().active_object(*id).unwrap();
            let ObjectRole::StackAbility(ability) = &state.role else {
                return false;
            };
            game.card_pack()
                .catalog()
                .ability(ability.definition)
                .and_then(|definition| definition.trigger.as_ref())
                .is_some_and(|trigger| trigger.observes(TriggerEventKind::SagaChapter(3)))
        })
}

#[test]
fn printed_historians_boon_final_chapter_and_control_in_recipient_roots() {
    for controller in [A, B] {
        for same_controller in [false, true] {
            let saga_owner = if same_controller {
                controller
            } else if controller == A {
                B
            } else {
                A
            };
            let mut game = fixture(controller, Some(saga_owner), 2, false);
            let mut id = 1;
            for count in 1..=2 {
                cast(&mut game, &mut id, controller, BOON, 4);
                finish_entry(&mut game, &mut id, controller, count);
            }
            assert_eq!(tokens(&game, "Soldier").len(), 3);
            cast(&mut game, &mut id, saga_owner, HISTORY, 3);
            let observers = if same_controller { 2 } else { 0 };
            finish_entry(&mut game, &mut id, saga_owner, 1 + observers);
            assert_eq!(tokens(&game, "Soldier").len(), 3 + observers);
            assert_eq!(tokens(&game, "Knight").len(), 1);
            let saga = object_in(&game, None, ZoneKind::Battlefield, HISTORY);
            assert_eq!(lore(&game, saga), 1);
            for _ in 0..400 {
                if lore(&game, saga) == 3 {
                    break;
                }
                assert!(tokens(&game, "Angel").is_empty(), "nonfinal chapter");
                advance(&mut game, &mut id);
            }
            assert_eq!(lore(&game, saga), 3);
            assert_eq!(tokens(&game, "Knight").len(), 2);
            order_triggers(&mut game, saga_owner, 1 + observers);
            assert!(final_chapter_on_stack(&game));
            assert!(tokens(&game, "Angel").is_empty(), "observer waits on stack");
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).expect("final chapter root");
                let mut next = id;
                if same_controller {
                    resolve(&mut copy, &mut next);
                    assert_eq!(tokens(&copy, "Angel").len(), 1);
                    resolve(&mut copy, &mut next);
                } else {
                    resolve(&mut copy, &mut next);
                    assert_eq!(stack_size(&copy), 0);
                }
                let angels = tokens(&copy, "Angel");
                assert_eq!(angels.len(), observers);
                if same_controller {
                    assert!(
                        final_chapter_on_stack(&copy),
                        "Angels can enter before the final chapter resolves"
                    );
                }
                for angel in angels {
                    check_token(
                        &copy,
                        angel,
                        controller,
                        "Angel",
                        4,
                        &["Flying", "Vigilance"],
                    );
                }
                for final_viewer in [A, B] {
                    root(&copy, final_viewer).expect("completed recipient root");
                }
            }
        }
    }
}

#[test]
fn printed_historians_boon_other_enchantment_and_opponent_control() {
    for boon_owner in [A, B] {
        for same_controller in [false, true] {
            let caster = if same_controller {
                boon_owner
            } else if boon_owner == A {
                B
            } else {
                A
            };
            let mut game = fixture(boon_owner, Some(caster), 1, true);
            let mut id = 1;
            cast(&mut game, &mut id, boon_owner, BOON, 4);
            finish_entry(&mut game, &mut id, boon_owner, 1);
            assert_eq!(tokens(&game, "Soldier").len(), 1);
            cast(&mut game, &mut id, caster, HISTORY, 3);
            for viewer in [A, B] {
                let mut copy = root(&game, viewer).expect("post-cast root");
                let mut next = id;
                let observers = usize::from(same_controller);
                finish_entry(&mut copy, &mut next, caster, 1 + observers);
                let soldiers = tokens(&copy, "Soldier");
                assert_eq!(soldiers.len(), 1 + observers);
                let enchantment = copy
                    .card_pack()
                    .catalog()
                    .registries
                    .card_types
                    .id_for("Enchantment")
                    .unwrap();
                for soldier in soldiers {
                    check_token(&copy, soldier, boon_owner, "Soldier", 1, &[]);
                    assert!(
                        copy.current_characteristics(soldier)
                            .unwrap()
                            .type_line
                            .card_types
                            .contains(&enchantment)
                    );
                }
                let knights = tokens(&copy, "Knight");
                assert_eq!(knights.len(), 1);
                assert!(
                    copy.current_characteristics(knights[0])
                        .unwrap()
                        .type_line
                        .card_types
                        .contains(&enchantment)
                );
                for final_viewer in [A, B] {
                    root(&copy, final_viewer).expect("post-entry root");
                }
            }
        }
    }
}
