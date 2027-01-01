//! Exercise a printed pair declaration in both the host and rebuilt games.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
pub(super) const BIRD: &str = "aeb6cb00-e8bd-4610-aa39-29663d9c9160";

fn fixture(source: &str, artifact: &str, plains: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = vec![
        (artifact, A, ZoneKind::Hand),
        (BIRD, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (PLAINS, A, ZoneKind::Battlefield),
        plains,
    ));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, owner, ZoneKind::Library), 4));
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
        MatchId([76; 16]),
        [76; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("initial recipient");
    }
    (game, id)
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let command = game.pending_command_id().unwrap();
        assert_eq!(command, ClientCommandId(*id));
        committed(&issued_payment(game, payment, command));
        *id += 1;
    } else {
        assert_ne!(oracle, BIRD, "the bird requires a recipient payment");
        committed(&outcome);
    }
}

pub(super) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&pass(game, id));
    committed(&pass(game, id));
}

fn answer(game: &mut MagicEngine, color: u32, previous: Option<u32>) {
    let pending = game.pending_mode_decision().expect("entry color");
    assert_eq!(pending.authority, A);
    assert_eq!(pending.player, A);
    assert_eq!(
        pending.modes,
        (1..=5)
            .filter(|n| Some(*n) != previous)
            .map(ModeId)
            .collect::<Vec<_>>()
    );
    assert!(pending.choose_none().is_none());
    let mut id = game.pending_command_id().unwrap().0;
    if let Some(first) = previous {
        assert!(pending.choose_modes(vec![ModeId(first)]).is_none());
        let forged = MagicCommand::ChooseModes {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            modes: vec![ModeId(first)],
        };
        let before = game.state().canonical_hash();
        let refusal = submit(game, &mut id, A, forged);
        assert!(matches!(
            &refusal,
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(game.state().canonical_hash(), before);
    }
    let choice = pending.choose_modes(vec![ModeId(color)]).unwrap();
    let result = issued(game, &mut id, A, &choice);
    if previous.is_some() {
        committed(&result);
    } else {
        assert!(
            matches!(&result, MagicOutcome::SuspendedModes(_)),
            "{result:?}"
        );
    }
}

fn check_wait(game: &MagicEngine, color: u32, previous: Option<u32>) {
    let mut chooser = root(game, A).expect("chooser continuation");
    answer(&mut chooser, color, previous);
    match root(game, B) {
        Ok(observer) => assert_eq!(observer.pending_mode_decision().unwrap().authority, A),
        Err(SimulationError::IncompleteKnowledge) if previous.is_some() => {}
        Err(error) => panic!("observer wait: {error:?}"),
    }
}

pub(super) fn enter(
    source: &str,
    artifact: &str,
    price: usize,
    generic_left: usize,
    colors: [u32; 2],
) -> MagicEngine {
    let (mut game, mut id) = fixture(source, artifact, price + generic_left + 1);
    // Pay for the artifact with white so the blue source remains available.
    tap_mana(&mut game, &mut id, A, PLAINS, price);
    cast(&mut game, &mut id, artifact);
    committed(&pass(&mut game, &mut id));
    let entry = pass(&mut game, &mut id);
    assert!(
        matches!(&entry, MagicOutcome::SuspendedModes(_)),
        "{entry:?}"
    );
    check_wait(&game, colors[0], None);
    answer(&mut game, colors[0], None);
    check_wait(&game, colors[1], Some(colors[0]));
    answer(&mut game, colors[1], Some(colors[0]));
    for viewer in [A, B] {
        let forged = root_with_graph(&game, viewer, |graph| {
            let permanent = graph
                .battlefield
                .iter_mut()
                .find(|row| {
                    row.designations.iter().any(|record| {
                        record.kind == vizier_magic_wire::state::CHOSEN_COLOR_DESIGNATION
                    })
                })
                .unwrap();
            let mut choices = permanent
                .designations
                .iter_mut()
                .filter(|record| record.kind == vizier_magic_wire::state::CHOSEN_COLOR_DESIGNATION);
            let first = choices.next().unwrap().value.clone();
            choices.next().unwrap().value = first;
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    }
    game
}

pub(super) fn cast_bird(game: &mut MagicEngine, id: &mut u64) {
    cast(game, id, BIRD);
}

pub(super) fn check(game: &MagicEngine, stack: usize, life: i64) {
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            assert_eq!(graph.stack.len(), stack);
            for player in &graph.players {
                assert_eq!(player.life.get(), if player.id == A { life } else { 20 });
            }
        })
        .expect("independent recipient after casting");
    }
}
