//! Printed Illusion // Reality from native and decoded recipient positions.
use crate::common::{
    issued, issued_payment, pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_content_magic::ManaColor;
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    Color, DecisionValue, ModeId, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPLIT: &str = "5af2689d-c45c-4d45-b6a9-f32e8410b336";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture(spell_target: bool) -> (MagicEngine, u64) {
    fixture_with_mana(spell_target, 1, 3)
}

fn fixture_with_mana(spell_target: bool, islands: usize, forests: usize) -> (MagicEngine, u64) {
    let candidates = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/sets/APC/candidates.jsonl"
    ));
    let split = candidates
        .lines()
        .find(|line| line.contains(SPLIT))
        .expect("printed APC source");
    let support = include_str!("ghostfire-blade-sources.jsonl");
    let thopter = support.lines().find(|line| line.contains(THOPTER)).unwrap();
    let bear = support.lines().find(|line| line.contains(BEAR)).unwrap();
    let support_knight = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/game/testdata/printed-knight-hexproof-sources.jsonl"
    ));
    let swords = support_knight
        .lines()
        .find(|line| line.contains(SWORDS))
        .unwrap();
    let plains = support.lines().find(|line| line.contains(PLAINS)).unwrap();
    let source = format!(
        "{split}\n{thopter}\n{bear}\n{swords}\n{plains}\n{}\n{}\n",
        r#"{"oracle_id":"b2c6aa39-2d2a-459c-a555-fb48ba993373","name":"Island","layout":"normal","mana_cost":"","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","produced_mana":["U"],"keywords":[]}"#,
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"],"keywords":[]}"#
    );
    let pack = wire_pack(&source);
    let mut rows = vec![
        (SPLIT, B, ZoneKind::Hand),
        (
            THOPTER,
            A,
            if spell_target {
                ZoneKind::Hand
            } else {
                ZoneKind::Battlefield
            },
        ),
        (BEAR, A, ZoneKind::Battlefield),
        (SWORDS, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (ISLAND, B, ZoneKind::Battlefield),
        islands,
    ));
    rows.extend(std::iter::repeat_n(
        (FOREST, B, ZoneKind::Battlefield),
        forests,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    if spell_target {
        let thopter = object_in(&game, Some(A), ZoneKind::Hand, THOPTER);
        assert!(matches!(
            submit(
                &mut game,
                &mut id,
                A,
                MagicCommand::CastSpell { object: thopter }
            ),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .player
            .active(),
        Some(A)
    );
    assert!(matches!(
        game.state().active_flow_context().unwrap().flow().priority,
        PriorityState::Window { holder: B, .. }
    ));
    (game, id)
}

fn act(
    game: &mut MagicEngine,
    id: &mut u64,
    command: MagicCommand,
    recipient: bool,
) -> MagicOutcome {
    if recipient {
        issued(game, id, B, &command)
    } else {
        submit(game, id, B, command)
    }
}

fn run(game: &mut MagicEngine, id: &mut u64, face: u32, spell_target: bool, recipient: bool) {
    // B casts during A's turn, using exactly the mana required by the chosen face.
    if face == 1 {
        tap_mana(game, id, B, ISLAND, 1);
    } else {
        tap_mana(game, id, B, FOREST, 3);
    }
    let spell = object_in(game, Some(B), ZoneKind::Hand, SPLIT);
    let MagicOutcome::SuspendedModes(modes) = act(
        game,
        id,
        MagicCommand::CastSpell { object: spell },
        recipient,
    ) else {
        panic!("split face choice")
    };
    assert_eq!(modes.authority, B);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "split face choice");
    }
    let independent = root(game, B).expect("acting recipient at face choice");
    let reconstructed = independent.pending_mode_decision().unwrap();
    assert_eq!(reconstructed.modes, modes.modes);
    assert_eq!((reconstructed.minimum, reconstructed.maximum), (1, 1));
    assert_eq!((modes.minimum, modes.maximum), (1, 1));
    assert_eq!(modes.modes, vec![ModeId(1), ModeId(2)]);
    assert!(modes.choose_modes(vec![ModeId(1), ModeId(2)]).is_none());
    assert!(modes.choose_one(ModeId(3)).is_none());
    let mut rejected = game.clone();
    let before = rejected.state().clone();
    let mut rid = rejected.pending_command_id().unwrap().0;
    let forged = MagicCommand::ChooseModes {
        decision_id: modes.id,
        decision_revision: modes.expected_revision,
        modes: vec![ModeId(1), ModeId(2)],
    };
    assert!(matches!(
        submit(&mut rejected, &mut rid, B, forged),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(rejected.state(), &before);
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::Suspended(targets) =
        act(game, id, modes.choose_one(ModeId(face)).unwrap(), recipient)
    else {
        panic!("target choice")
    };
    assert_eq!(targets.authority, B);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "target choice");
    }
    let independent = root(game, B).expect("acting recipient at target choice");
    let independent_target = object_in(
        &independent,
        None,
        if spell_target {
            ZoneKind::Stack
        } else {
            ZoneKind::Battlefield
        },
        THOPTER,
    );
    let reconstructed = independent.pending_target_decision().unwrap();
    assert!(
        reconstructed
            .choose_single(Target::Object(independent_target))
            .is_some()
    );
    assert!(reconstructed.choose_single(Target::Player(A)).is_none());
    if face == 2 {
        let independent_bear = object_in(&independent, None, ZoneKind::Battlefield, BEAR);
        assert!(
            reconstructed
                .choose_single(Target::Object(independent_bear))
                .is_none()
        );
    }
    let target = object_in(
        game,
        None,
        if spell_target {
            ZoneKind::Stack
        } else {
            ZoneKind::Battlefield
        },
        THOPTER,
    );
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        game.current_characteristics(target).unwrap().colors.bits(),
        0
    );
    assert_eq!(
        game.current_characteristics(bear).unwrap().colors.bits(),
        ManaColor::Green.runtime_bit()
    );
    assert!(targets.choose_single(Target::Player(A)).is_none());
    assert!(targets.choose_single(Target::Object(target)).is_some());
    if face == 2 {
        assert!(targets.choose_single(Target::Object(bear)).is_none());
    }
    let mut rejected = game.clone();
    let before = rejected.state().clone();
    let mut rid = rejected.pending_command_id().unwrap().0;
    let illegal = if face == 2 {
        Target::Object(bear)
    } else {
        Target::Player(A)
    };
    let forged = MagicCommand::ChooseTargets {
        decision_id: targets.id,
        decision_revision: targets.expected_revision,
        groups: vec![TargetSelection {
            group_id: targets.groups[0].id,
            targets: vec![illegal],
            divisions: vec![],
        }],
    };
    assert!(matches!(
        submit(&mut rejected, &mut rid, B, forged),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(rejected.state(), &before);
    *id = game.pending_command_id().unwrap().0;
    let outcome = act(
        game,
        id,
        targets.choose_single(Target::Object(target)).unwrap(),
        recipient,
    );
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            if recipient {
                assert!(matches!(
                    issued_payment(game, &payment, ClientCommandId(*id)),
                    MagicOutcome::Committed(_)
                ));
                *id += 1;
            } else {
                crate::common::finish_payment(game, id, MagicOutcome::SuspendedPayment(payment));
            }
        }
        other => panic!("cast payment: {other:?}"),
    }
    let mana = game
        .project(B)
        .players
        .into_iter()
        .find(|p| p.id == B)
        .unwrap()
        .mana;
    assert_eq!(
        (mana.blue, mana.green),
        (0, 0),
        "selected face consumes its entire exact pool"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "selected face on stack");
        assert_eq!(
            game.project(viewer).stack.last().unwrap().split_face_index,
            Some(face - 1)
        );
    }
    if face == 2 {
        resolve(game, id);
        let destroyed = object_in(game, Some(A), ZoneKind::Graveyard, THOPTER);
        assert!(region(game, A, ZoneKind::Graveyard).contains(&destroyed));
        let resolved = object_in(game, Some(B), ZoneKind::Graveyard, SPLIT);
        assert!(region(game, B, ZoneKind::Graveyard).contains(&resolved));
        assert_eq!(region(game, B, ZoneKind::Graveyard).len(), 1);
        assert_eq!(
            game.current_characteristics(bear).unwrap().colors.bits(),
            ManaColor::Green.runtime_bit()
        );
        assert!(game.project(B).stack.is_empty());
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "illusion-reality", "Reality resolved");
            let copy = root(game, viewer).expect("recipient root after Reality");
            object_in(&copy, Some(A), ZoneKind::Graveyard, THOPTER);
            object_in(&copy, Some(B), ZoneKind::Graveyard, SPLIT);
            assert!(copy.project(viewer).stack.is_empty());
            let copied_bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
            assert_eq!(
                copy.current_characteristics(copied_bear)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Green.runtime_bit()
            );
        }
    } else {
        // A pass can commit while resolution stores the choice in flight.
        // Check before and after each pass so we never pass a pending choice.
        assert!(game.pending_value_decision().is_none());
        for _ in 0..2 {
            if game.pending_value_decision().is_some() {
                break;
            }
            object_in(game, None, ZoneKind::Stack, SPLIT);
            let outcome = pass(game, id);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ),
                "Illusion priority before color choice: {outcome:?}"
            );
            if let MagicOutcome::SuspendedValueChoice(ref offered) = outcome {
                assert_eq!(game.pending_value_decision().as_ref(), Some(offered));
            }
        }
        let choice = game
            .pending_value_decision()
            .expect("Illusion must choose a color on resolution");
        assert_eq!(choice.player, B);
        assert_eq!(choice.authority, B);
        assert_eq!(choice.source, object_in(game, None, ZoneKind::Stack, SPLIT));
        assert!(game.project(A).value_choice.is_none());
        assert_eq!(
            game.project(B).value_choice.unwrap().candidates,
            choice.candidates
        );
        assert_eq!(choice.candidates.len(), 5);
        for color in [
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ] {
            assert!(choice.candidates.contains(&DecisionValue::Color(color)));
        }
        let red = DecisionValue::Color(Color::Red);
        assert!(choice.candidates.contains(&red));
        let mut rejected = game.clone();
        let before = rejected.state().clone();
        let mut rid = rejected.pending_command_id().unwrap().0;
        let invalid = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(false),
        };
        assert!(matches!(
            submit(&mut rejected, &mut rid, B, invalid),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(rejected.state(), &before);
        let mut rejected = game.clone();
        let before = rejected.state().clone();
        let mut rid = rejected.pending_command_id().unwrap().0;
        let wrong_player = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: red,
        };
        assert!(matches!(
            submit(&mut rejected, &mut rid, A, wrong_player),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(rejected.state(), &before);
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "illusion-reality", "color choice");
        }
        let independent = root(game, B).expect("acting recipient at color choice");
        let reconstructed = independent.pending_value_decision().unwrap();
        assert_eq!(reconstructed.candidates, choice.candidates);
        assert_eq!((reconstructed.player, reconstructed.authority), (B, B));
        assert_eq!(
            reconstructed.source,
            object_in(&independent, None, ZoneKind::Stack, SPLIT)
        );
        *id = game.pending_command_id().unwrap().0;
        let command = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: red,
        };
        assert!(matches!(
            act(game, id, command, recipient),
            MagicOutcome::Committed(_)
        ));
        assert!(game.pending_value_decision().is_none());
        object_in(game, Some(B), ZoneKind::Graveyard, SPLIT);
        assert_eq!(game.project(B).stack.len(), usize::from(spell_target));
        assert_eq!(
            game.current_characteristics(target).unwrap().colors.bits(),
            ManaColor::Red.runtime_bit()
        );
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "illusion-reality", "target is red");
            let copy = root(game, viewer).expect("recipient root after color choice");
            object_in(&copy, Some(B), ZoneKind::Graveyard, SPLIT);
            assert_eq!(copy.project(viewer).stack.len(), usize::from(spell_target));
            let copied_target = object_in(
                &copy,
                None,
                if spell_target {
                    ZoneKind::Stack
                } else {
                    ZoneKind::Battlefield
                },
                THOPTER,
            );
            assert_eq!(
                copy.current_characteristics(copied_target)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Red.runtime_bit()
            );
        }
        if spell_target {
            assert_eq!(object_in(game, None, ZoneKind::Stack, THOPTER), target);
            resolve(game, id);
        }
        let permanent = object_in(game, None, ZoneKind::Battlefield, THOPTER);
        if !spell_target {
            assert_eq!(permanent, target);
        }
        assert!(game.project(B).stack.is_empty());
        object_in(game, Some(B), ZoneKind::Graveyard, SPLIT);
        assert_eq!(
            game.current_characteristics(permanent)
                .unwrap()
                .colors
                .bits(),
            ManaColor::Red.runtime_bit(),
            "the color change follows the targeted spell onto the battlefield"
        );
        for viewer in [A, B] {
            view_roundtrip_and_root(
                game,
                viewer,
                "illusion-reality",
                "permanent after resolution",
            );
            let copy = root(game, viewer).expect("recipient root after permanent resolution");
            object_in(&copy, Some(B), ZoneKind::Graveyard, SPLIT);
            assert!(copy.project(viewer).stack.is_empty());
            let copied_permanent = object_in(&copy, None, ZoneKind::Battlefield, THOPTER);
            assert_eq!(
                copy.current_characteristics(copied_permanent)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Red.runtime_bit()
            );
            let copied_bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
            assert_eq!(
                copy.current_characteristics(copied_bear)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Green.runtime_bit()
            );
        }
        for _ in 0..160 {
            let flow = game.state().active_flow_context().unwrap();
            let turn = &flow.flow().turn;
            if turn.player.active() == Some(B)
                && turn.phase == PhaseKind::PrecombatMain
                && turn.step.is_none()
            {
                break;
            }
            if turn.step == Some(StepKind::DeclareAttackers)
                && flow.flow().priority == PriorityState::Unavailable
            {
                let active = turn.player.active().unwrap();
                let defender = if active == A { B } else { A };
                assert!(matches!(
                    submit(
                        game,
                        id,
                        active,
                        MagicCommand::DeclareAttackers {
                            attackers: vec![],
                            defender,
                            bands: vec![],
                            attacker_defenders: vec![]
                        }
                    ),
                    MagicOutcome::Committed(_)
                ));
            } else {
                assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
            }
        }
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        assert_eq!(
            (turn.player.active(), turn.phase, turn.step),
            (Some(B), PhaseKind::PrecombatMain, None)
        );
        let permanent = object_in(game, None, ZoneKind::Battlefield, THOPTER);
        assert_eq!(
            game.current_characteristics(permanent)
                .unwrap()
                .colors
                .bits(),
            0,
            "color expires at cleanup"
        );
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, "illusion-reality", "after cleanup");
            let copy = root(game, viewer).expect("recipient root after cleanup");
            object_in(&copy, Some(B), ZoneKind::Graveyard, SPLIT);
            assert!(copy.project(viewer).stack.is_empty());
            let copied_bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
            assert_eq!(
                copy.current_characteristics(copied_bear)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Green.runtime_bit()
            );
            let copied_permanent = object_in(&copy, None, ZoneKind::Battlefield, THOPTER);
            assert_eq!(
                copy.current_characteristics(copied_permanent)
                    .unwrap()
                    .colors
                    .bits(),
                0
            );
        }
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "illusion-reality", "final outcome");
    }
}

#[test]
fn printed_illusion_reality_faces_from_native_and_recipient_roots() {
    for (face, spell_target) in [(1, false), (1, true), (2, false)] {
        let (mut native, mut id) = fixture(spell_target);
        for viewer in [A, B] {
            view_roundtrip_and_root(&native, viewer, "illusion-reality", "before cast");
            let mut branch = root(&native, viewer).expect("decoded independent root");
            let mut branch_id = 7000 + u64::from(viewer.0) * 100;
            run(&mut branch, &mut branch_id, face, spell_target, true);
        }
        run(&mut native, &mut id, face, spell_target, false);
    }
}

#[path = "illusion/negative.rs"]
mod negative;
