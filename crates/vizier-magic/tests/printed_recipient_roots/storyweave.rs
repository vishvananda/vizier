//! The first matching group is one event, including after restoration from
//! either player's view. Each branch rebinds the objects of its own root.

use crate::common::{advance_quietly, issued, issued_payment, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_content_magic::{
    CounterKind, PlayerRuleContribution, StaticRestriction, decode_player_rule_contribution,
};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{CardSubstrate, ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, counter_kind_id,
};
use vizier_rules::CountEvent;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const STORY: &str = "94389047-4976-4be2-aaca-25dcdc538abe";
const HISTORY: &str = "c15bb7eb-aaaa-4468-9641-8f706d6137e8";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const VAULTS: &str = "1e9c473e-bd65-4e1f-b2ab-cac58dc581c9";
const BRUTE: &str = "986ba716-3921-4f64-9acf-703200d666f6";
const MARAUDER: &str = "1552c6d1-f20a-4303-acf2-2fdd432a98e4";
const SEAGUARD: &str = "48cc79b8-f7a5-474b-bd88-7cd6ae673086";
const COURSER: &str = "a9b345ea-3e34-48cf-8ab8-887c2b67df9c";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("storyweave.jsonl"));
    let mut rows = vec![
        (HISTORY, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (STORY, A, ZoneKind::Hand),
        (VAULTS, A, ZoneKind::Hand),
        (COURSER, A, ZoneKind::Hand),
        (MARAUDER, A, ZoneKind::Graveyard),
        (BRUTE, A, ZoneKind::Graveyard),
        (MEMNITE, A, ZoneKind::Graveyard),
        (SEAGUARD, B, ZoneKind::Graveyard),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 11));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 3));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            zone,
            owner,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([82; 16]),
        [82; 32],
        pack,
        &PuzzleSetup {
            life: [20; 2],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Storyweave", stage);
    }
}

fn counters(game: &MagicEngine, oracle: &str, kind: CounterKind) -> i64 {
    let id = object_in(game, None, ZoneKind::Battlefield, oracle);
    let flow = game.state().active_flow_context().unwrap();
    let (_, object) = flow.objects().find(|(object, _)| *object == id).unwrap();
    object
        .counters
        .get(&counter_kind_id(kind))
        .map_or(0, |n| n.get())
}

fn waiting(game: &MagicEngine) -> usize {
    game.state()
        .active_effects()
        .filter(|(_, effect)| {
            let program = game.card_pack().catalog().program(effect.program);
            matches!(
                program.and_then(decode_player_rule_contribution),
                Some((_, PlayerRuleContribution::Restriction(StaticRestriction::CountRule(body))))
                    if body.rule.event == CountEvent::NextEntry
            )
        })
        .count()
}

fn pay(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected a payment")
    };
    views(game, "mana payment");
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
    views(game, "on stack");
}

fn story(game: &mut MagicEngine, id: &mut u64, mode: ModeId, target: &str, wrong: &str) {
    views(game, "start");
    let object = object_in(game, Some(A), ZoneKind::Hand, STORY);
    let MagicOutcome::SuspendedModes(modes) =
        issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("expected mode choice")
    };
    views(game, "mode");
    assert!(modes.choose_none().is_none());
    assert!(modes.choose_modes(vec![ModeId(1), ModeId(2)]).is_none());
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::Suspended(targets) =
        issued(game, id, A, &modes.choose_modes(vec![mode]).unwrap())
    else {
        panic!("expected mode-local target")
    };
    views(game, "target");
    let permanent = |oracle| Target::Object(object_in(game, None, ZoneKind::Battlefield, oracle));
    assert!(targets.choose_single(permanent(wrong)).is_none());
    let command = targets.choose_single(permanent(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    pay(game, id, outcome);
    resolve(game, id);
}

fn chapters(game: &mut MagicEngine, id: &mut u64) {
    story(game, id, ModeId(2), HISTORY, BEAR);
    assert_eq!(counters(game, HISTORY, CounterKind::Lore), 2);
    assert_eq!(waiting(game), 1);
    views(game, "two chapters pending");
    let order = game.pending_trigger_order_decision().unwrap();
    assert_eq!(order.candidates.len(), 2);
    let command = order.choose(order.candidates.clone()).unwrap();
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
    views(game, "chapters on stack");
    resolve(game, id);
    views(game, "first Knight");
    resolve(game, id);
    views(game, "second Knight");
    let flow = game.state().active_flow_context().unwrap();
    let mut knights = 0;
    for (id, object) in flow.objects() {
        if matches!(
            object
                .representation
                .card_like()
                .map(|card| &card.substrate),
            Some(CardSubstrate::Token { .. })
        ) {
            knights += 1;
            assert!(object.counters.is_empty());
            assert_eq!(
                game.current_characteristics(id)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                2
            );
        }
    }
    assert_eq!(knights, 2);
    assert_eq!(waiting(game), 1);
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    pay(game, id, outcome);
    resolve(game, id);
    views(game, "entry");
}

#[test]
fn first_group_consumes_the_rule_in_both_roots() {
    let mut game = fixture();
    let mut id = 1;
    chapters(&mut game, &mut id);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        assert_eq!(waiting(&branch), 1);
        let mut next = 100;
        cast(&mut branch, &mut next, VAULTS);
        for (oracle, expected) in [(BRUTE, 2), (MARAUDER, 2), (MEMNITE, 0), (SEAGUARD, 0)] {
            assert_eq!(
                counters(&branch, oracle, CounterKind::PlusOnePlusOne),
                expected
            );
        }
        assert_eq!(waiting(&branch), 0);
        let mut consumed = root(&branch, viewer).unwrap();
        assert_eq!(waiting(&consumed), 0);
        cast(&mut consumed, &mut next, COURSER);
        assert_eq!(counters(&consumed, COURSER, CounterKind::PlusOnePlusOne), 0);
    }
}

#[test]
fn creature_mode_never_creates_an_entry_rule() {
    let mut game = fixture();
    let mut id = 1;
    story(&mut game, &mut id, ModeId(1), BEAR, HISTORY);
    views(&game, "creature mode resolved");
    assert_eq!(counters(&game, BEAR, CounterKind::PlusOnePlusOne), 2);
    assert_eq!(counters(&game, HISTORY, CounterKind::Lore), 0);
    assert_eq!(waiting(&game), 0);
    cast(&mut game, &mut id, COURSER);
    assert_eq!(counters(&game, COURSER, CounterKind::PlusOnePlusOne), 0);
}

#[test]
fn unused_rule_expires_at_cleanup_in_both_roots() {
    let mut game = fixture();
    let mut id = 1;
    chapters(&mut game, &mut id);
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).unwrap();
        let mut next = 100;
        for _ in 0..40 {
            let flow = branch.state().active_flow_context().unwrap();
            let turn = &flow.flow().turn;
            if turn.normal_turn_player == B && turn.phase == PhaseKind::Beginning {
                break;
            }
            assert!(matches!(
                advance_quietly(&mut branch, &mut next),
                MagicOutcome::Committed(_)
            ));
        }
        assert_eq!(
            branch
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .normal_turn_player,
            B
        );
        assert_eq!(waiting(&branch), 0);
        views(&branch, "unused rule expired");
    }
}
