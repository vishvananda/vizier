//! A printed multikicker cast with X = 1 and two additional targets.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{CheckedI64, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, VariableId, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SimulationError, Target, TargetSelection, VariableSelection,
};

const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
pub(crate) const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

pub(crate) fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn puzzle(source: &str, spell: &str, land: &str) -> MagicEngine {
    let pack = wire_pack(source);
    let mut rows = vec![
        (spell, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (THOPTER, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([95; 16]),
        [95; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            &pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn choose_numbers(game: &mut MagicEngine) {
    let pending = game.pending_variable_decision().unwrap();
    assert_eq!(pending.variables.len(), 2);
    assert_eq!(pending.variables[0].id, VariableId(0));
    assert_eq!(pending.variables[1].id, VariableId(1));
    let command = |x| MagicCommand::ChooseVariables {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        variables: vec![
            VariableSelection {
                variable: VariableId(0),
                value: CheckedI64::new(x),
            },
            VariableSelection {
                variable: VariableId(1),
                value: CheckedI64::new(2),
            },
        ],
    };
    let mut id = game.pending_command_id().unwrap().0;
    // Each answer is individually in range, but X = 2 plus two kicks costs six.
    assert!(matches!(
        &submit(game, &mut id, A, command(2)),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        &issued(game, &mut id, A, &command(1)),
        MagicOutcome::Suspended(_)
    ));
}

fn choose_targets(game: &mut MagicEngine, selected: Vec<Vec<Target>>) {
    let pending = game.pending_target_decision().unwrap();
    assert_eq!(pending.groups.len(), selected.len());
    let groups = pending
        .groups
        .iter()
        .zip(selected)
        .map(|(offer, targets)| {
            assert!(!offer.allow_repeated);
            assert_eq!(offer.minimum, offer.maximum);
            assert_eq!(usize::try_from(offer.minimum).unwrap(), targets.len());
            TargetSelection {
                group_id: offer.id,
                targets,
                divisions: vec![],
            }
        })
        .collect::<Vec<_>>();
    let command = |groups| MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups,
    };
    let mut id = game.pending_command_id().unwrap().0;
    let mut repeated = groups.clone();
    repeated.last_mut().unwrap().targets[1] = groups[0].targets[0];
    assert!(matches!(
        &submit(game, &mut id, A, command(repeated)),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        &issued(game, &mut id, A, &command(groups)),
        MagicOutcome::SuspendedPayment(_)
    ));
}

fn pay(game: &mut MagicEngine) {
    let payment = game.pending_payment().unwrap();
    assert!(!payment.kicker_available);
    let mut id = game.pending_command_id().unwrap().0;
    let late = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::Kick,
    };
    assert!(matches!(
        &submit(game, &mut id, A, late),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        &issued_payment(game, &payment, ClientCommandId(id)),
        MagicOutcome::Committed(_)
    ));
}

fn resolve(mut game: MagicEngine, check: fn(&MagicEngine)) {
    {
        let flow = game.state().active_flow_context().unwrap();
        let spell = flow
            .objects()
            .find_map(|(_, state)| {
                if let ObjectRole::Spell(spell) = &state.role {
                    Some(spell)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(spell.choices.times_kicked, 2);
        assert_eq!(spell.choices.variables.len(), 1);
        assert_eq!(spell.choices.variables[&VariableId(0)].get(), 1);
        let count: usize = spell
            .choices
            .target_groups
            .iter()
            .map(|group| group.targets.len())
            .sum();
        assert_eq!(count, 3);
    }
    let mut id = 100;
    for _ in 0..2 {
        assert!(matches!(
            &pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    check(&game);
    for viewer in [A, B] {
        check(&root(&game, viewer).unwrap());
    }
}

pub(crate) fn prove(
    source: &str,
    spell: &str,
    land: &str,
    select: fn(&MagicEngine) -> Vec<Vec<Target>>,
    check: fn(&MagicEngine),
) {
    let game = puzzle(source, spell, land);
    view_roundtrip_and_root(&game, A, spell, "before casting");
    let mut cast = root(&game, B).unwrap();
    let mut id = 100;
    let object = object_in(&cast, Some(A), ZoneKind::Hand, spell);
    assert!(matches!(
        &issued(&mut cast, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::SuspendedVariables(_)
    ));
    view_roundtrip_and_root(&cast, B, spell, "private numbers");
    assert!(matches!(
        root_with_graph(&cast, A, |graph| {
            let offer = graph.pending_variables.as_mut().unwrap();
            offer.variables[1].maximum = CheckedI64::new(99);
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let mut numbers = root(&cast, A).unwrap();
    choose_numbers(&mut numbers);
    view_roundtrip_and_root(&numbers, B, spell, "private targets");
    assert!(matches!(
        root_with_graph(&numbers, A, |graph| {
            let offer = graph.pending_targets.as_mut().unwrap();
            offer.announcement.choices.as_mut().unwrap().times_kicked = 1;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let mut targets = root(&numbers, A).unwrap();
    let selected = select(&targets);
    choose_targets(&mut targets, selected);
    view_roundtrip_and_root(&targets, B, spell, "private payment");
    assert!(matches!(
        root_with_graph(&targets, A, |graph| {
            let offer = graph.pending_payment.as_mut().unwrap();
            let groups = &mut offer.announcement.target_groups;
            let first = groups[0][0];
            groups.last_mut().unwrap()[1] = first;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    let mut paid = root(&targets, A).unwrap();
    pay(&mut paid);
    assert!(matches!(
        root_with_graph(&paid, B, |graph| {
            let spell = &mut graph.stack[0].references;
            spell.choices.as_mut().unwrap().times_kicked = 0;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    for viewer in [A, B] {
        resolve(root(&paid, viewer).unwrap(), check);
    }
}
