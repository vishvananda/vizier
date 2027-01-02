//! Printed-card tests for public APNAP choices on resolving stack objects.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(super) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

pub(super) fn start(
    source: &str,
    spell: &str,
    land: &str,
    cost: usize,
    rows: &[(&str, PlayerId, ZoneKind)],
) -> MagicEngine {
    let pack = wire_pack(source);
    let mut cards = rows.to_vec();
    cards.push((spell, A, ZoneKind::Hand));
    cards.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), cost));
    for player in [A, B] {
        cards.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 3));
    }
    let cards = cards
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
        MatchId([177; 16]),
        [177; 32],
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
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("initial recipient");
    }
    tap_mana(&mut game, &mut id, A, land, cost);
    let object = object_in(&game, Some(A), ZoneKind::Hand, spell);
    let mut outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(ref payment) = outcome {
        let command = game.pending_command_id().unwrap();
        outcome = issued_payment(&mut game, payment, command);
        id = command.0 + 1;
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for _ in 0..6 {
        for viewer in [A, B] {
            root(&game, viewer).expect("stack recipient");
        }
        let outcome = pass(&mut game, &mut id);
        // The start of the resolution is committed with the first question.
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        if let Some(question) = game.pending_value_decision() {
            assert_eq!(question.player, A);
            return game;
        }
    }
    panic!("no public choice on the stack")
}

pub(super) fn choose(
    game: &mut MagicEngine,
    player: PlayerId,
    answer: DecisionValue,
) -> MagicOutcome {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (player, player));
    assert!(pending.candidates.contains(&answer));
    let mut id = game.pending_command_id().unwrap().0;
    issued(
        game,
        &mut id,
        player,
        &MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: answer,
        },
    )
}

#[test]
fn collective_selectors_require_the_right_visit_and_replay_the_completed_types() {
    use vizier_rules::{
        GATHERED_COLORS_CAPTURE, GATHERED_CREATURE_TYPES_CAPTURE, NativeRegistry, Operation,
        SelectorKind, choice_prefix, verify,
    };
    let compiler = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let rules = vizier_content_magic_compiler::default_ruleset().unwrap();
    for (rows, selector, tag, opcode, waits) in [
        (
            include_str!("grave_sifter.jsonl"),
            SelectorKind::ObjectsWithOwnersChosenType,
            GATHERED_CREATURE_TYPES_CAPTURE,
            68,
            2,
        ),
        (
            include_str!("selective_obliteration.jsonl"),
            SelectorKind::ObjectsWithControllersChosenColor,
            GATHERED_COLORS_CAPTURE,
            69,
            1,
        ),
    ] {
        assert_eq!(selector.tag(), opcode);
        assert_eq!(SelectorKind::from_tag(opcode), Some(selector));
        assert_eq!(SelectorKind::from_tag(255), None);
        let card = compiler
            .compile_json_line(rows.lines().next().unwrap(), &rules)
            .unwrap();
        let mut program = card.abilities[0].program.clone();
        assert_eq!(choice_prefix::staged_gap(&program), None);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::Select { selector: emitted, .. } if *emitted == selector)));
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(op, Operation::Simultaneous { .. }))
                .count(),
            1
        );
        let positions = choice_prefix::waiting_positions(&program).unwrap();
        assert_eq!(positions.len(), waits);
        for position in &positions {
            let staged = choice_prefix::staged_choice(&program, position).unwrap();
            assert!(staged.kept_captures.contains(&tag));
        }
        let registry = NativeRegistry::default();
        verify(&program, &registry).unwrap();
        let visit = program
            .operations
            .iter_mut()
            .find_map(|op| {
                let Operation::ForEach { operations, .. } = op else {
                    return None;
                };
                Some(operations)
            })
            .unwrap();
        let Operation::Choose { maximum, .. } = &mut visit[0] else {
            unreachable!()
        };
        *maximum = 2;
        assert!(verify(&program, &registry).is_err());
    }
}
