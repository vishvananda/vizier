//! Shared printed-card setup and recipient checks for face-down exile grants.
use crate::common::{advance_quietly, issued, issued_payment, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, TypedValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticEffectState,
    SimulationError, Target, ViewerProjection,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
pub(crate) const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

pub(crate) fn fixture(cards: &str, source: &str, prize: &str) -> MagicEngine {
    let pack = wire_pack(cards);
    let mut rows = vec![
        (A, source, ZoneKind::Battlefield),
        (A, SWAMP, ZoneKind::Battlefield),
        (A, SWAMP, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((A, FOREST, ZoneKind::Library), 5));
    rows.extend(std::iter::repeat_n((B, prize, ZoneKind::Library), 5));
    let cards = rows
        .into_iter()
        .map(|(owner, oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let game = MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20, 20],
        },
    )
    .unwrap();
    for viewer in [A, B] {
        root(&game, viewer).expect("initial recipient root");
    }
    game
}

fn exiled(game: &MagicEngine) -> bool {
    let context = game.state().active_flow_context().unwrap();
    !context
        .objects_in(context.location(ZoneKind::Exile, None).unwrap())
        .unwrap()
        .is_empty()
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

/// Exercise natural combat damage to reach the poison threshold. In the
/// absence of an attacker every turn is advanced by ordinary passes.
pub(crate) fn until_exile(game: &mut MagicEngine, attacker: Option<&str>) {
    let mut id = 1;
    let mut attacks = 0;
    for _ in 0..130 {
        if exiled(game) {
            assert_eq!(attacks, if attacker.is_some() { 2 } else { 0 });
            return;
        }
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        let window = matches!(flow.flow().priority, PriorityState::Window { .. });
        let outcome = if !window && turn.step == Some(StepKind::DeclareBlockers) {
            submit(
                game,
                &mut id,
                B,
                MagicCommand::DeclareBlockers { blocks: vec![] },
            )
        } else if !window
            && turn.step == Some(StepKind::DeclareAttackers)
            && turn.normal_turn_player == A
            && let Some(source) = attacker
        {
            attacks += 1;
            let object = object_in(game, None, ZoneKind::Battlefield, source);
            issued(
                game,
                &mut id,
                A,
                &MagicCommand::DeclareAttackers {
                    attackers: vec![object],
                    defender: B,
                    attacker_defenders: vec![],
                    bands: vec![],
                },
            )
        } else {
            advance_quietly(game, &mut id)
        };
        committed(&outcome);
    }
    panic!("missing end-step exile");
}

pub(crate) fn next_main(game: &mut MagicEngine) {
    let mut id = 500;
    for _ in 0..60 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain
            && turn.normal_turn_player == A
            && turn.step.is_none()
        {
            return;
        }
        committed(&advance_quietly(game, &mut id));
    }
    panic!("missing main phase");
}

/// Reconstruct both viewpoints and make sure the nonlooker's independent
/// simulation still lets the grantee see the card, even after turn changes.
pub(crate) fn private_roots(game: &MagicEngine, oracle: &str) -> [MagicEngine; 2] {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    [A, B].map(|viewer| {
        let copy = root_with_graph(game, viewer, |graph| {
            let mut hidden = graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .filter(|row| row.representation.is_face_down());
            let card = hidden.next().expect("one face-down exile");
            assert!(hidden.next().is_none());
            assert_eq!(card.owner, B);
            assert_eq!(
                card.representation.card_definition(),
                (viewer == A).then_some(definition)
            );
        })
        .expect("independent root");
        for seat in [A, B] {
            let view = copy.project(seat);
            let exile = view
                .zones
                .iter()
                .find(|zone| zone.kind == ZoneKind::Exile)
                .unwrap();
            assert_eq!(exile.count, 1);
            assert_eq!(exile.cards.len(), usize::from(seat == A));
            if seat == A {
                assert_eq!(exile.cards[0].definition, definition);
            }
        }
        copy
    })
}

fn grant(effects: &mut [SemanticEffectState]) -> &mut SemanticEffectState {
    effects
        .iter_mut()
        .find(|effect| {
            matches!(
                effect.captured.as_slice(),
                [
                    TypedValue::Object(_),
                    TypedValue::Integer(_),
                    TypedValue::Integer(_)
                ]
            )
        })
        .expect("lasting grant")
}

pub(crate) fn check_forgeries(game: &MagicEngine) {
    for viewer in [A, B] {
        let changed = root_with_graph(game, viewer, |graph| {
            grant(&mut graph.effects).controller = Some(B);
        });
        assert!(matches!(changed, Err(SimulationError::InvalidObservation)));
        let changed = root_with_graph(game, viewer, |graph| {
            grant(&mut graph.effects).captured[2] = TypedValue::Integer(0_i64.into());
        });
        assert!(matches!(changed, Err(SimulationError::InvalidObservation)));
        let changed = root_with_graph(game, viewer, |graph| {
            grant(&mut graph.effects).captured[1] = TypedValue::Integer(1_i64.into());
        });
        assert!(matches!(changed, Err(SimulationError::InvalidObservation)));
    }
}

pub(crate) fn rejected(game: &MagicEngine, command: &MagicCommand) {
    let mut copy = game.clone();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    assert!(
        game.player_view_action_for_command(&mut projection, A, command)
            .is_err()
    );
    let mut id = 800;
    let result = submit(&mut copy, &mut id, A, command.clone());
    assert!(matches!(&result, MagicOutcome::Rejected(_)));
    assert_eq!(game.state(), copy.state());
}

fn private_wait(game: &MagicEngine) -> MagicEngine {
    assert!(matches!(
        root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, A).expect("acting recipient restores the private continuation")
}

/// Cast by issued handle, resume from each fresh recipient continuation
/// and pay the off-color mana cost using only the two Swamps.
pub(crate) fn cast(mut game: MagicEngine, oracle: &str) -> MagicEngine {
    let mut id = 1_000;
    let object = object_in(&game, None, ZoneKind::Exile, oracle);
    let start = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if oracle == SHOCK {
        assert!(matches!(&start, MagicOutcome::Suspended(_)));
        game = private_wait(&game);
        let choice = game.pending_target_decision().unwrap();
        let land = object_in(&game, None, ZoneKind::Battlefield, SWAMP);
        assert!(choice.choose_single(Target::Object(land)).is_none());
        let target = choice.choose_single(Target::Player(B)).unwrap();
        id = game.pending_command_id().unwrap().0;
        let outcome = issued(&mut game, &mut id, A, &target);
        assert!(matches!(&outcome, MagicOutcome::SuspendedPayment(_)));
    } else {
        assert!(matches!(&start, MagicOutcome::SuspendedPayment(_)));
    }
    game = private_wait(&game);
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    committed(&issued_payment(&mut game, &payment, command));
    assert!(!exiled(&game));
    for viewer in [A, B] {
        root(&game, viewer).expect("public spell on stack");
    }
    id = 2_000;
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        root(&game, viewer).expect("after resolution");
    }
    game
}
