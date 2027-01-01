//! The step player chooses a different permanent. The Aura remains the dealer.
use crate::common::{finish_payment, issued, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    DamageRecipient, MagicEventKind, ObjectReference, ObjectRole, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AURA: &str = "d37a361e-83e8-4f0a-bd09-3135fb918471";
const HOST: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOOD: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";

fn permanent(game: &MagicEngine, name: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, name)
}

fn trigger(game: &MagicEngine) -> bool {
    let aura = permanent(game, AURA);
    game.state().active_objects().any(|(_, object)| {
        matches!(&object.role, ObjectRole::StackAbility(ability)
            if ability.controller == A && ability.source == ObjectReference::Live(aura))
    })
}

fn upkeep(payment: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("unnatural_hunger.jsonl"));
    let mut rows = vec![
        (HOST, B, ZoneKind::Battlefield, None),
        (AURA, A, ZoneKind::Battlefield, Some(0)),
        (CRAB, A, ZoneKind::Battlefield, None),
        (FOREST, B, ZoneKind::Battlefield, None),
        (GROWTH, B, ZoneKind::Hand, None),
        (FOREST, B, ZoneKind::Library, None),
        (FOREST, A, ZoneKind::Library, None),
    ];
    if payment {
        rows.push((FOOD, B, ZoneKind::Battlefield, None));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone, attached_to)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            attached_to,
            tapped: false,
            plus_one_counters: 0,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([89; 16]),
        [89; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for viewer in [A, B] {
        assert!(!trigger(&root(&game, viewer).unwrap()));
    }
    let mut id = 1;
    for _ in 0..32 {
        if trigger(&game) {
            let context = game.state().active_flow_context().unwrap();
            assert_eq!(context.flow().turn.step, Some(StepKind::Upkeep));
            assert!(matches!(
                context.flow().priority,
                PriorityState::Window { holder: B, .. }
            ));
            return (game, id);
        }
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        let result = if flow.turn.step == Some(StepKind::DeclareAttackers)
            && matches!(flow.priority, PriorityState::Unavailable)
        {
            submit(
                &mut game,
                &mut id,
                A,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    attacker_defenders: vec![],
                    defender: B,
                    bands: vec![],
                },
            )
        } else {
            pass(&mut game, &mut id)
        };
        assert!(matches!(result, MagicOutcome::Committed(_)));
    }
    panic!("missing upkeep trigger");
}

fn check_result(game: &MagicEngine, damage: i64) {
    let players = &game.state().active_instance().players;
    assert_eq!(players[&A].life.get(), 20);
    assert_eq!(players[&B].life.get(), 20 - damage);
    assert!(!trigger(game));
    permanent(game, HOST);
    if damage == 0 {
        object_in(game, Some(B), ZoneKind::Graveyard, FOOD);
    }
}

fn check_damage(game: &MagicEngine, amount: i64) {
    let source = ObjectReference::Live(permanent(game, AURA));
    let mut count = 0;
    for event in game.batches().iter().flat_map(|batch| &batch.events) {
        if let MagicEventKind::DamageDealt(damage) = &event.kind {
            for hit in &damage.assignments {
                assert_eq!(hit.source, source);
                assert!(!hit.combat);
                assert!(matches!(hit.recipients.as_slice(),
                    [DamageRecipient::Player { player, amount: n, .. }]
                        if *player == B && n.get() == amount));
                count += 1;
            }
        }
    }
    assert_eq!(count, usize::from(amount > 0));
    check_result(game, amount);
    for viewer in [A, B] {
        check_result(&root(game, viewer).unwrap(), amount);
    }
}

#[test]
fn only_the_upkeep_player_can_offer_a_different_creature() {
    let (game, id) = upkeep(true);
    for viewer in [A, B] {
        let mut stack = root(&game, viewer).unwrap();
        assert!(trigger(&stack));
        let mut next = id;
        assert!(matches!(
            pass(&mut stack, &mut next),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut stack, &mut next),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
        let mut hidden = false;
        let observer = root_with_graph(&stack, A, |graph| hidden = graph.is_private_wait_for(A));
        if hidden {
            assert!(matches!(
                observer,
                Err(SimulationError::IncompleteKnowledge)
            ));
        } else {
            assert!(
                observer
                    .unwrap()
                    .pending_object_choice_decision()
                    .is_none_or(|decision| decision.authority == B)
            );
        }
        for pay in [false, true] {
            let mut payer = root(&stack, B).unwrap();
            let mut id = payer.pending_command_id().unwrap().0;
            let choice = payer.pending_object_choice_decision().unwrap();
            assert_eq!(choice.authority, B);
            assert_eq!(choice.player, B);
            let food = permanent(&payer, FOOD);
            assert_eq!(choice.candidates, vec![food]);
            for excluded in [HOST, CRAB, FOREST, AURA] {
                assert!(choice.choose(permanent(&payer, excluded)).is_none());
            }
            let command = if pay {
                choice.choose(food).unwrap()
            } else {
                choice.cancel()
            };
            assert!(matches!(
                issued(&mut payer, &mut id, B, &command),
                MagicOutcome::Committed(_)
            ));
            if !pay {
                assert!(region(&payer, B, ZoneKind::Graveyard).is_empty());
                permanent(&payer, FOOD);
            }
            check_damage(&payer, if pay { 0 } else { 2 });
        }
    }
}

#[test]
fn unavailable_payment_reads_power_after_a_response() {
    let (game, mut id) = upkeep(false);
    let mut caster = root(&game, B).unwrap();
    let object = object_in(&caster, Some(B), ZoneKind::Hand, GROWTH);
    let MagicOutcome::Suspended(target) =
        issued(&mut caster, &mut id, B, &MagicCommand::CastSpell { object })
    else {
        panic!("missing creature target");
    };
    let command = target
        .choose_single(Target::Object(permanent(&caster, HOST)))
        .unwrap();
    let result = issued(&mut caster, &mut id, B, &command);
    finish_payment(&mut caster, &mut id, result);
    resolve(&mut caster, &mut id);
    for viewer in [A, B] {
        let mut stack = root(&caster, viewer).unwrap();
        assert!(trigger(&stack));
        assert_eq!(
            stack
                .current_characteristics(permanent(&stack, HOST))
                .unwrap()
                .power
                .unwrap()
                .get(),
            5
        );
        let mut next = id;
        resolve(&mut stack, &mut next);
        assert!(stack.pending_object_choice_decision().is_none());
        check_damage(&stack, 5);
    }
}
