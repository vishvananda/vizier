//! Per-token optional Equipment choices through independent recipient roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CREW: &str = "ced584a8-7548-4b4e-8ccf-04b66d255539";
const GAMBIT: &str = "cf113674-f809-4b97-9e8d-e22385446ddb";
const MACHETE: &str = "394fae8f-3757-4e08-b97c-5d7c451f4e72";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = include_str!("equipment_per_token.jsonl");

fn fixture(spell: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (spell, A, ZoneKind::Hand),
        (MACHETE, A, ZoneKind::Battlefield),
    ];
    // Seven Mountains pay either spell after the Gambit's one-Equipment discount.
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 7));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 5));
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
        MatchId([209; 16]),
        [209; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..32 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main phase")
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "equipment-per-token", stage);
    }
}

fn token_stats(game: &MagicEngine) -> Vec<(i64, i64)> {
    let flow = game.state().active_flow_context().unwrap();
    let tokens: Vec<ObjectId> = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| {
            flow.objects()
                .find(|(object, _)| object == id)
                .unwrap()
                .1
                .is_token()
        })
        .collect();

    let mut stats: Vec<_> = tokens
        .into_iter()
        .map(|token| {
            let current = game.current_characteristics(token).unwrap();
            assert_eq!(current.controller, Some(A));
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get(),
            )
        })
        .collect();
    stats.sort_unstable();
    stats
}

fn resolve_choices(pending: &MagicEngine, attach: bool, count: usize, power: i64, toughness: i64) {
    let mut branch = root(pending, A).expect("chooser independent root");
    let mut choices = 0;
    while let Some(choice) = branch.pending_object_group_decision() {
        assert_eq!(choice.player, A);
        assert_eq!(choice.authority, A);
        assert_eq!(choice.minimum, 0);
        assert_eq!(choice.maximum, 1);
        let equipment = object_in(&branch, None, ZoneKind::Battlefield, MACHETE);
        assert_eq!(choice.candidates.as_slice(), &[equipment]);
        let picks = if attach && choices == 0 {
            vec![equipment]
        } else {
            vec![]
        };
        let command = choice.choose(picks).expect("optional equipment selection");
        let mut id = branch.pending_command_id().unwrap().0;
        let outcome = issued(&mut branch, &mut id, A, &command);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "choice: {outcome:?}"
        );
        choices += 1;
        if choices < count {
            views(&branch, "between tokens");
            branch = root(&branch, A).expect("next token independent root");
        }
        assert!(choices <= count, "at most one selection per token");
    }
    assert_eq!(choices, count, "one choice for each created token");
    let mut expected = vec![(power, toughness); count];
    if attach {
        expected[0] = (power + 2, toughness + 1);
    }
    expected.sort_unstable();
    assert_eq!(token_stats(&branch), expected);
    views(&branch, if attach { "accepted" } else { "declined" });
    for viewer in [A, B] {
        let independent = root(&branch, viewer).expect("resolved independent root");
        assert_eq!(token_stats(&independent), expected, "viewer {viewer:?}");
    }
}

#[test]
fn printed_equipment_per_created_token_choices_survive_recipient_roots() {
    for (spell, count, power, toughness) in [(CREW, 1, 2, 1), (GAMBIT, 5, 2, 2)] {
        let (mut game, mut id) = fixture(spell);
        views(&game, "initial");
        let object = object_in(&game, Some(A), ZoneKind::Hand, spell);
        tap_mana(
            &mut game,
            &mut id,
            A,
            MOUNTAIN,
            if spell == CREW { 4 } else { 7 },
        );
        let result = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
        assert!(
            matches!(result, MagicOutcome::SuspendedPayment(_)),
            "spell payment: {result:?}"
        );
        views(&game, "payment");
        let mut payer = root(&game, A).expect("payment independent root");
        let payment = payer.pending_payment().unwrap();
        let pending_id = payer.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(&mut payer, &payment, pending_id),
            MagicOutcome::Committed(_)
        ));
        views(&payer, "cast");
        let mut pid = pending_id.0 + 1;
        assert!(matches!(
            pass(&mut payer, &mut pid),
            MagicOutcome::Committed(_)
        ));
        let result = pass(&mut payer, &mut pid);
        assert!(
            matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
            "per-token choice: {result:?}"
        );
        views(&payer, "choice");
        assert_eq!(token_stats(&payer), vec![(power, toughness); count]);
        // The chooser can resume the selection. The other player sees
        // a private wait until the command has completed.
        assert!(matches!(
            root(&payer, B),
            Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
        ));
        resolve_choices(&payer, false, count, power, toughness);
        resolve_choices(&payer, true, count, power, toughness);
    }
}
