//! The number of arrivals survives both the registration and the trigger.
use crate::common::{advance_quietly, issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, StepKind, TypedValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn fixture(creatures: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(SPELL, A, ZoneKind::Hand),
        card(CRAB, B, ZoneKind::Battlefield),
    ];
    for creature in creatures {
        cards.push(card(creature, A, ZoneKind::Battlefield));
    }
    for _ in 0..6 {
        cards.push(card(PLAINS, A, ZoneKind::Battlefield));
        for player in [A, B] {
            cards.push(card(BEAR, player, ZoneKind::Library));
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([96; 16]),
        [96; 32],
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
            &pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

const SOURCE: &str = include_str!("arrival_count.jsonl");
const SPELL: &str = "169a4a77-12ff-4997-9550-bdcd456aa2f7";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn cast(game: &mut MagicEngine, id: &mut u64, kicked: bool, names: &[&str]) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::SuspendedModes(forms) = &outcome else {
        panic!("expected a casting form {outcome:?}");
    };
    let command = forms
        .choose_one(ModeId(if kicked { 2 } else { 1 }))
        .unwrap();
    let outcome = issued(game, id, A, &command);
    let MagicOutcome::Suspended(decision) = &outcome else {
        panic!("expected a target group {outcome:?}");
    };
    let [group] = decision.groups.as_slice() else {
        panic!("expected one target group");
    };
    if kicked {
        assert_eq!(group.minimum, 0);
        assert!(group.maximum >= 3);
    } else {
        assert_eq!((group.minimum, group.maximum), (1, 1));
    }
    let answer = |cards: &[&str]| MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: cards
                .iter()
                .map(|name| Target::Object(permanent(game, name)))
                .collect(),
            divisions: Vec::new(),
        }],
    };
    let invalid = if kicked {
        vec![BEAR, BEAR]
    } else {
        vec![BEAR, MEMNITE]
    };
    for command in [answer(&invalid), answer(&[CRAB])] {
        let mut control = game.clone();
        let rejected = submit(&mut control, id, A, command);
        assert!(
            matches!(&rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(
            game.state().canonical_hash(),
            control.state().canonical_hash()
        );
    }
    let command = answer(names);
    let outcome = issued(game, id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = &outcome else {
        panic!("expected payment {outcome:?}");
    };
    let pending = game.pending_command_id().unwrap();
    let paid = issued_payment(game, payment, pending);
    assert!(matches!(&paid, MagicOutcome::Committed(_)), "{paid:?}");
    *id = pending.0 + 1;
}

fn passes(game: &mut MagicEngine, id: &mut u64, players: [PlayerId; 2]) {
    for player in players {
        let result = issued(game, id, player, &MagicCommand::PassPriority);
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
    }
}

fn check_tokens(game: &MagicEngine, expected: usize) {
    let context = game.state().active_flow_context().unwrap();
    let mut count = 0;
    let registry = &game.card_pack().catalog().registries;
    for (object, state) in context.objects() {
        if !state.is_token() {
            continue;
        }
        count += 1;
        let bird = game.current_characteristics(object).unwrap();
        assert_eq!(bird.controller, Some(A));
        assert_eq!(bird.power.unwrap().get(), 4);
        assert_eq!(bird.toughness.unwrap().get(), 4);
        assert!(bird.colors.contains(vizier_content_magic::ManaColor::White));
        assert!(
            bird.keywords
                .contains(&registry.keywords.id_for("Flying").unwrap())
        );
        for subtype in ["Bird", "Soldier"] {
            assert!(
                bird.type_line
                    .subtypes
                    .contains(&registry.subtypes.id_for(subtype).unwrap())
            );
        }
    }
    assert_eq!(count, expected);
}

fn next_upkeep(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..40 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.step == Some(StepKind::Upkeep) {
            assert_eq!(turn.normal_turn_player, B);
            return;
        }
        let result = advance_quietly(game, id);
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
    }
    panic!("next upkeep not reached");
}

#[test]
fn arrival_count_roundtrips_both_forms_before_and_at_upkeep() {
    for (kicked, targets) in [
        (false, &[BEAR][..]),
        (true, &[][..]),
        (true, &[MEMNITE, BEAR][..]),
    ] {
        let (mut game, mut id) = fixture(&[BEAR, MEMNITE, THOPTER]);
        for viewer in [A, B] {
            root(&game, viewer).unwrap();
        }
        cast(&mut game, &mut id, kicked, targets);
        for viewer in [A, B] {
            let mut on_stack = root(&game, viewer).unwrap();
            let mut next = id;
            passes(&mut on_stack, &mut next, [A, B]);
            assert_eq!(region(&on_stack, A, ZoneKind::Hand).len(), targets.len());
        }
        passes(&mut game, &mut id, [A, B]);
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), targets.len());
        for viewer in [A, B] {
            let mut restored = root(&game, viewer).unwrap();
            check_tokens(&restored, 0);
            let forged = root_with_graph(&game, viewer, |graph| {
                let capture = &mut graph.effects[0].captured;
                assert!(matches!(capture.as_slice(), [TypedValue::Integer(total)]
                    if usize::try_from(total.get()) == Ok(targets.len())));
                capture[0] = TypedValue::Integer((-1_i64).into());
            });
            assert!(forged.is_err());
            let mut next = id;
            next_upkeep(&mut restored, &mut next);
            check_tokens(&restored, 0);
            let forged = root_with_graph(&restored, viewer, |graph| {
                graph.stack[0]
                    .references
                    .triggered
                    .as_mut()
                    .unwrap()
                    .captures
                    .clear();
            });
            assert!(forged.is_err());
            let mut trigger = root(&restored, viewer).unwrap();
            passes(&mut trigger, &mut next, [B, A]);
            check_tokens(&trigger, targets.len());
            for player in [A, B] {
                check_tokens(&root(&trigger, player).unwrap(), targets.len());
            }
        }
    }
}
