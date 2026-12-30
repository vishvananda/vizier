//! The supplied OTC printing, including X-dependent targets and both modes.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, VariableId, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "e7564d66-767c-4cd9-a5f0-0f2488a4a74b";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ARTIFACT: &str = "e4a6c421-bef1-4360-a2dc-ae9c61d86b2f";
const ENCHANTMENT: &str = "8e0cea9c-3110-4728-9378-76849e33bb90";
const PRINTING: &str = r#"{"id":"9519bb3a-bed3-48e8-93ae-9e9b2e7d646a","oracle_id":"e7564d66-767c-4cd9-a5f0-0f2488a4a74b","name":"Heliod's Intervention","original_set_codes":[],"layout":"normal","mana_cost":"{X}{W}{W}","type_line":"Instant","oracle_text":"Choose one —\n• Destroy X target artifacts and/or enchantments.\n• Target player gains twice X life.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper","mtgo"],"set":"otc","collector_number":"81","scryfall_uri":"https://scryfall.com/card/otc/81/heliods-intervention?utm_source=api","all_parts":[],"card_faces":[]}"#;

fn fixture() -> (MagicEngine, u64) {
    let companions = [
        include_str!("bola-sources.jsonl"),
        include_str!("throne-sources.jsonl"),
    ];
    let mut source = format!("{PRINTING}\n");
    for oracle in [PLAINS, BEAR, ARTIFACT, ENCHANTMENT] {
        let line = companions
            .iter()
            .flat_map(|file| file.lines())
            .find(|line| line.contains(oracle))
            .expect("printed companion source");
        source.push_str(line);
        source.push('\n');
    }
    let pack = wire_pack(&source);
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (ARTIFACT, B, ZoneKind::Battlefield),
        (ENCHANTMENT, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
        MatchId([128; 16]),
        [128; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, PLAINS, 4);
    (game, id)
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Heliod's Intervention", stage);
    }
}

fn announced_x(game: &MagicEngine, x: i64) {
    let spell = object_in(game, None, ZoneKind::Stack, SPELL);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == spell).unwrap().1;
    let ObjectRole::Spell(spell) = &state.role else {
        panic!("spell on stack")
    };
    assert_eq!(
        spell.choices.variables.get(&VariableId(0)).map(|x| x.get()),
        Some(x)
    );
    assert_eq!(
        spell
            .payment
            .payments
            .iter()
            .map(|p| p.amount.get())
            .sum::<i64>(),
        x + 2
    );
}

fn targets(game: &mut MagicEngine, id: &mut u64, destroy: bool, x: i64) -> MagicOutcome {
    let decision = game
        .pending_target_decision()
        .expect("restored target choice");
    assert_eq!(decision.authority, A);
    assert_eq!(decision.groups.len(), 1);
    let group = &decision.groups[0];
    let expected = if destroy {
        u32::try_from(x).unwrap()
    } else {
        1
    };
    assert_eq!((group.minimum, group.maximum), (expected, expected));
    assert!(!group.allow_repeated);
    let bear = Target::Object(object_in(game, None, ZoneKind::Battlefield, BEAR));
    let selected = if destroy {
        let artifact = Target::Object(object_in(game, None, ZoneKind::Battlefield, ARTIFACT));
        let enchantment = Target::Object(object_in(game, None, ZoneKind::Battlefield, ENCHANTMENT));
        assert!(group.legal_targets.contains(&artifact));
        assert!(group.legal_targets.contains(&enchantment));
        assert!(!group.legal_targets.contains(&bear));
        let illegal_choices = if x == 0 {
            vec![vec![artifact]]
        } else {
            vec![
                vec![artifact],
                vec![artifact, artifact],
                vec![artifact, bear],
            ]
        };
        for illegal in illegal_choices {
            let mut rejected = game.clone();
            let before = rejected.state().clone();
            let mut rejected_id = rejected.pending_command_id().unwrap().0;
            let command = MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups: vec![TargetSelection {
                    group_id: group.id,
                    targets: illegal,
                    divisions: vec![],
                }],
            };
            assert!(matches!(
                submit(&mut rejected, &mut rejected_id, A, command),
                MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
            ));
            assert_eq!(rejected.state(), &before);
        }
        if x == 0 {
            vec![]
        } else {
            vec![artifact, enchantment]
        }
    } else {
        let player = Target::Player(B);
        assert!(group.legal_targets.contains(&player));
        assert!(!group.legal_targets.contains(&bear));
        // The player remains mandatory even when X is zero.
        let mut rejected = game.clone();
        let before = rejected.state().clone();
        let mut rejected_id = rejected.pending_command_id().unwrap().0;
        let command = MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: vec![],
                divisions: vec![],
            }],
        };
        assert!(matches!(
            submit(&mut rejected, &mut rejected_id, A, command),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(rejected.state(), &before);
        vec![player]
    };
    let command = MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: selected,
            divisions: vec![],
        }],
    };
    issued(game, id, A, &command)
}

fn announce(game: &mut MagicEngine, id: &mut u64, destroy: bool, x: i64) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    let (mut saw_mode, mut saw_x, mut saw_target, mut saw_payment) = (false, false, false, false);
    for _ in 0..6 {
        if matches!(outcome, MagicOutcome::Committed(_)) {
            break;
        }
        views(game, "announcement");
        *game = root(game, A).expect("independent authority root");
        *id = game.pending_command_id().expect("pending command").0;
        outcome = match outcome {
            MagicOutcome::SuspendedModes(_) => {
                assert!(!saw_mode);
                let decision = game.pending_mode_decision().expect("restored modes");
                assert_eq!(decision.authority, A);
                assert_eq!(decision.modes.len(), 2);
                assert!(decision.choose_modes(vec![]).is_none());
                assert!(decision.choose_modes(decision.modes.clone()).is_none());
                let command = decision
                    .choose_modes(vec![decision.modes[usize::from(!destroy)]])
                    .unwrap();
                saw_mode = true;
                issued(game, id, A, &command)
            }
            MagicOutcome::SuspendedVariables(_) => {
                assert!(!saw_x);
                let decision = game.pending_variable_decision().expect("restored X");
                assert_eq!(decision.authority, A);
                saw_x = true;
                issued(game, id, A, &decision.choose_x(x.into()).unwrap())
            }
            MagicOutcome::Suspended(_) => {
                assert!(!saw_target);
                saw_target = true;
                targets(game, id, destroy, x)
            }
            MagicOutcome::SuspendedPayment(_) => {
                assert!(!saw_payment);
                let payment = game.pending_payment().expect("restored payment");
                assert_eq!(payment.authority, A);
                saw_payment = true;
                let result = issued_payment(game, &payment, ClientCommandId(*id));
                if matches!(result, MagicOutcome::Committed(_)) {
                    *id += 1;
                }
                result
            }
            other => panic!("announcement: {other:?}"),
        };
    }
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "announcement: {outcome:?}"
    );
    assert!(saw_mode && saw_x && saw_target && saw_payment);
}

#[test]
fn printed_heliods_intervention_x_modes_survive_recipient_roots() {
    for (destroy, x) in [(true, 2), (false, 2), (true, 0), (false, 0)] {
        let (initial, _) = fixture();
        views(&initial, "before cast");
        for viewer in [A, B] {
            let mut cast = root(&initial, viewer).expect("precast independent root");
            let mut id = 1000 + u64::from(viewer.0) * 100;
            announce(&mut cast, &mut id, destroy, x);
            announced_x(&cast, x);
            views(&cast, "paid spell on stack");
            for observer in [A, B] {
                let mut branch = root(&cast, observer).expect("stack independent root");
                announced_x(&branch, x);
                let mut next = 3000 + u64::from(observer.0) * 100;
                resolve(&mut branch, &mut next);
                object_in(&branch, Some(A), ZoneKind::Graveyard, SPELL);
                let destroyed = destroy && x > 0;
                let zone = if destroyed {
                    ZoneKind::Graveyard
                } else {
                    ZoneKind::Battlefield
                };
                object_in(
                    &branch,
                    if destroyed { Some(B) } else { None },
                    zone,
                    ARTIFACT,
                );
                object_in(
                    &branch,
                    if destroyed { Some(B) } else { None },
                    zone,
                    ENCHANTMENT,
                );
                object_in(&branch, None, ZoneKind::Battlefield, BEAR);
                assert_eq!(
                    branch.state().root_instance().players[&B].life.get(),
                    if destroy { 20 } else { 20 + 2 * x }
                );
                views(&branch, "resolved");
            }
        }
    }
}
