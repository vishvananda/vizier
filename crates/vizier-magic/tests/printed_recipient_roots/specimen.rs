//! Printed Station attack threshold and captured defender across recipient roots.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    ObjectReference, ObjectRole, PhaseKind, PriorityState, StepKind, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHIP: &str = "fb84b94c-dc8c-4182-9b96-abd092b20981";
const PILOT: &str = "4aec7624-e406-45a4-b2b6-2e8d29f6268a";
const ENSOUL: &str = "02628058-c9d8-4265-afd1-3fb697ec89f7";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const CADET: &str = "39780477-01ba-40c6-8fe6-2178efb10b92";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn fixture(threshold: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("specimen-sources.jsonl"));
    let mut rows = vec![
        (SHIP, A, ZoneKind::Hand),
        (PILOT, A, ZoneKind::Battlefield),
        (ORNITHOPTER, A, ZoneKind::Battlefield),
    ];
    if !threshold {
        rows.push((ENSOUL, A, ZoneKind::Hand));
    }
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 6));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Library), 5));
    rows.extend(
        [BAUBLE, BAUBLE, GIANT, CADET, ORNITHOPTER, ISLAND]
            .map(|name| (name, B, ZoneKind::Library)),
    );
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).expect("pinned Oracle card"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: u32::from(threshold && name == PILOT),
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([173; 16]),
        [173; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance_until(&mut game, &mut id, |e| {
        let turn = &e.state().active_flow_context().unwrap().flow().turn;
        turn.phase == PhaseKind::PrecombatMain && turn.step.is_none()
    });
    // Cast the ship with its printed {5}{U}, so its entry target decision
    // belongs to the live resolving command rather than puzzle initialization.
    tap_mana(&mut game, &mut id, A, ISLAND, 6);
    let source = object_in(&game, Some(A), ZoneKind::Hand, SHIP);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: source },
    );
    finish_payment(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    if let Some(choice) = game.pending_target_decision() {
        assert_eq!(choice.player, A, "entry trigger chooser");
        let ship = object_in(&game, None, ZoneKind::Battlefield, SHIP);
        let flow = game.state().active_flow_context().unwrap();
        let (_, pending) = flow
            .objects()
            .find(|(object, _)| *object == choice.spell)
            .unwrap();
        let ObjectRole::StackAbility(ability) = &pending.role else {
            panic!("unexpected entry target choice: {choice:?}");
        };
        assert_eq!(ability.source, ObjectReference::Live(ship));
        let command = choice.decline().expect("ship entry permits zero targets");
        id = game.pending_command_id().expect("entry command").0;
        let outcome = submit(&mut game, &mut id, A, command);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "decline entry target: {outcome:?}"
        );
    }
    if !stack(&game).is_empty() {
        resolve(&mut game, &mut id);
    }
    // The next A turn clears summoning sickness and untaps mana for Ensoul.
    let entry_turn = game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .ordinal;
    advance_until(&mut game, &mut id, |e| {
        let turn = &e.state().active_flow_context().unwrap().flow().turn;
        turn.ordinal > entry_turn
            && turn.player.id() == A
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
    });
    if !threshold {
        tap_mana(&mut game, &mut id, A, ISLAND, 2);
        let ship = object_in(&game, None, ZoneKind::Battlefield, SHIP);
        cast_target(&mut game, &mut id, A, ENSOUL, ship);
        resolve(&mut game, &mut id);
    }
    let ship = object_in(&game, None, ZoneKind::Battlefield, SHIP);
    let pilot = object_in(&game, None, ZoneKind::Battlefield, PILOT);
    assert_eq!(
        game.current_characteristics(pilot)
            .unwrap()
            .power
            .unwrap()
            .get(),
        if threshold { 9 } else { 8 }
    );
    let MagicOutcome::SuspendedPayment(payment) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: ship,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("Station must request its printed tap cost")
    };
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![pilot],
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "station payment: {outcome:?}"
    );
    resolve(&mut game, &mut id);
    let flow = game.state().active_flow_context().unwrap();
    let (_, object) = flow.objects().find(|(id, _)| *id == ship).unwrap();
    assert_eq!(
        object
            .counters
            .values()
            .map(|count| count.get())
            .sum::<i64>(),
        if threshold { 9 } else { 8 }
    );
    let current = game.current_characteristics(ship).unwrap();
    let creature = game
        .card_pack()
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    assert!(
        current.type_line.card_types.contains(&creature),
        "Ensoul animates the eight-counter control"
    );
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        if threshold { (4, 7) } else { (5, 5) }
    );
    (game, id)
}

fn advance_until(engine: &mut MagicEngine, id: &mut u64, target: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..100 {
        if target(engine) {
            return;
        }
        let flow = engine.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        let phase = turn.phase;
        let step = turn.step;
        let priority = flow.flow().priority.clone();
        let outcome =
            if step == Some(StepKind::DeclareAttackers) && priority == PriorityState::Unavailable {
                let attacker = turn.player.active().expect("active turn player");
                let defender = if attacker == A { B } else { A };
                submit(
                    engine,
                    id,
                    attacker,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender,
                        bands: Vec::new(),
                        attacker_defenders: Vec::new(),
                    },
                )
            } else {
                assert!(
                    matches!(priority, PriorityState::Window { .. }),
                    "unexpected turn action: phase={phase:?} step={step:?} priority={priority:?}"
                );
                pass(engine, id)
            };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: phase={phase:?} step={step:?} priority={priority:?} outcome={outcome:?}"
        );
    }
    panic!("combat step not reached")
}

fn library(engine: &MagicEngine, player: PlayerId, zone: ZoneKind) -> Vec<vizier_core::CardDefId> {
    let flow = engine.state().active_flow_context().unwrap();
    region(engine, player, zone)
        .into_iter()
        .map(|object| {
            flow.objects()
                .find(|(id, _)| *id == object)
                .unwrap()
                .1
                .representation
                .card_like()
                .unwrap()
                .card_definition()
                .unwrap()
        })
        .collect()
}

fn declare(game: &mut MagicEngine, id: &mut u64) {
    advance_until(game, id, |e| {
        e.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
    });
    let ship = object_in(game, None, ZoneKind::Battlefield, SHIP);
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::DeclareAttackers {
            attackers: vec![ship],
            defender: B,
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "attacking: {outcome:?}"
    );
}

fn stack(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .to_vec()
}
fn assert_captured(game: &MagicEngine) {
    let ship = object_in(game, None, ZoneKind::Battlefield, SHIP);
    let ids = stack(game);
    assert_eq!(ids.len(), 1, "one threshold attack trigger");
    let flow = game.state().active_flow_context().unwrap();
    let (_, object) = flow.objects().find(|(id, _)| *id == ids[0]).unwrap();
    let ObjectRole::StackAbility(ability) = &object.role else {
        panic!("trigger must be a stack ability")
    };
    assert_eq!(ability.controller, A);
    assert_eq!(ability.source, ObjectReference::Live(ship));
    assert_eq!(
        ability.captured,
        [TypedValue::Player(B)],
        "attacked defender is captured at declaration"
    );
}

#[test]
fn specimen_freighter_threshold_attack_captures_defender_in_both_roots() {
    for threshold in [false, true] {
        let (mut game, mut id) = fixture(threshold);
        let before_a = library(&game, A, ZoneKind::Library);
        let before_b = library(&game, B, ZoneKind::Library);
        assert_eq!(before_b.len(), 5);
        declare(&mut game, &mut id);
        assert_eq!(library(&game, A, ZoneKind::Library), before_a);
        assert_eq!(library(&game, B, ZoneKind::Library), before_b);
        if !threshold {
            assert!(
                stack(&game).is_empty(),
                "eight counters cannot grant the attack trigger"
            );
            for viewer in [A, B] {
                view_roundtrip_and_root(
                    &game,
                    viewer,
                    "specimen-freighter",
                    "eight-counter-attack",
                );
                let branch = root(&game, viewer).expect("eight-counter independent root");
                assert!(stack(&branch).is_empty());
                assert_eq!(library(&branch, A, ZoneKind::Library), before_a);
                assert_eq!(library(&branch, B, ZoneKind::Library), before_b);
                assert!(region(&branch, B, ZoneKind::Graveyard).is_empty());
            }
            continue;
        }
        assert_captured(&game);
        for viewer in [A, B] {
            view_roundtrip_and_root(
                &game,
                viewer,
                "specimen-freighter",
                "pending-nine-counter-trigger",
            );
            let mut branch = root(&game, viewer).expect("independent root before mill resolves");
            assert_captured(&branch);
            assert_eq!(library(&branch, B, ZoneKind::Library), before_b);
            let mut branch_id = 9100 + u64::from(viewer.0) * 100;
            resolve(&mut branch, &mut branch_id);
            assert!(stack(&branch).is_empty());
            assert_eq!(
                library(&branch, A, ZoneKind::Library),
                before_a,
                "attacker's library must not be milled"
            );
            assert_eq!(library(&branch, B, ZoneKind::Library), before_b[..1]);
            let mut actual = library(&branch, B, ZoneKind::Graveyard);
            let mut expected = before_b[1..].to_vec();
            actual.sort();
            expected.sort();
            assert_eq!(
                actual, expected,
                "the exact top four defender cards must be milled"
            );
        }
    }
}
