//! Resolve an entry choice, then spend or float the resulting production.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    CHOSEN_COLOR_DESIGNATION, ManaKind, ModeId, ObjectReference, PhaseKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
    SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(source: &str, artifact: &str, cost: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(source);
    let mut rows = vec![
        (artifact, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (CRAB, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Hand),
        (FOREST, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield),
        cost,
    ));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((CRAB, owner, ZoneKind::Library), 4));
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
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
    panic!("precombat main phase");
}

#[track_caller]
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn permanent(game: &MagicEngine, owner: PlayerId, oracle: &str) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let context = game.state().active_flow_context().unwrap();
    context
        .objects()
        .find(|(id, object)| {
            object
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
                && matches!(
                    &object.role,
                    vizier_magic_wire::state::ObjectRole::Permanent(_)
                )
                && game.current_characteristics(*id).unwrap().controller == Some(owner)
        })
        .unwrap()
        .0
}

fn power(game: &MagicEngine, owner: PlayerId, oracle: &str) -> i64 {
    game.current_characteristics(permanent(game, owner, oracle))
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    committed(&issued_payment(game, &payment, command));
    *id = command.0 + 1;
}

fn choose_green(game: &mut MagicEngine, id: &mut u64) {
    let pending = game.pending_mode_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert_eq!(pending.modes, (1..=5).map(ModeId).collect::<Vec<_>>());
    let command = pending.choose_modes(vec![ModeId(5)]).unwrap();
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &command));
}

fn check_tap(game: &mut MagicEngine, id: &mut u64, player: PlayerId, artifact: &str, count: usize) {
    let source = permanent(game, player, FOREST);
    let command = MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        },
    };
    committed(&issued(game, id, player, &command));
    let mana = &game
        .state()
        .active_instance()
        .players
        .get(&player)
        .unwrap()
        .mana;
    assert_eq!(mana.len(), count);
    assert!(
        mana.iter()
            .all(|unit| unit.kind == ManaKind::Green && unit.amount.get() == 1)
    );
    assert_eq!(mana[0].source, ObjectReference::Live(source));
    if count == 2 {
        assert_eq!(
            mana[1].source,
            ObjectReference::Live(permanent(game, A, artifact))
        );
        assert!(mana[1].restrictions.is_empty());
    }
}

fn cast_bear(game: &mut MagicEngine, id: &mut u64, opposing_power: i64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, BEAR);
    let command = MagicCommand::CastSpell { object };
    assert!(matches!(
        &issued(game, id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    view_roundtrip_and_root(game, B, "chosen mana", "private payment");
    let mut payer = root(game, A).unwrap();
    let mut next = payer.pending_command_id().unwrap().0;
    pay(&mut payer, &mut next);
    resolve(&mut payer, &mut next);
    assert_eq!(power(&payer, A, BEAR), 3);
    pay(game, id);
    resolve(game, id);
    for viewer in [A, B] {
        let rebuilt = root(game, viewer).unwrap();
        assert_eq!(power(&rebuilt, A, BEAR), 3);
        assert_eq!(power(&rebuilt, B, BEAR), opposing_power);
        assert!(
            rebuilt
                .state()
                .active_instance()
                .players
                .get(&A)
                .unwrap()
                .mana
                .is_empty()
        );
    }
}

pub(crate) fn exercise(
    source: &str,
    artifact: &str,
    cost: usize,
    opposing_power: i64,
    opposing_mana: usize,
) {
    let (mut game, mut id) = fixture(source, artifact, cost);
    for viewer in [A, B] {
        let initial = root(&game, viewer).unwrap();
        assert_eq!(power(&initial, B, BEAR), 2);
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, cost);
    let object = object_in(&game, Some(A), ZoneKind::Hand, artifact);
    let issued_cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if matches!(&issued_cast, MagicOutcome::SuspendedPayment(_)) {
        pay(&mut game, &mut id);
    } else {
        committed(&issued_cast);
    }
    committed(&pass(&mut game, &mut id));
    assert!(matches!(
        &pass(&mut game, &mut id),
        MagicOutcome::SuspendedModes(_)
    ));
    for viewer in [A, B] {
        let mut pending = root(&game, viewer).unwrap();
        let decision = pending.pending_mode_decision().unwrap();
        let answer = decision.choose_modes(vec![ModeId(5)]).unwrap();
        assert_eq!(
            pending
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(viewer, 7),
                    viewer,
                    &answer,
                )
                .is_ok(),
            viewer == A
        );
        if viewer == A {
            let mut next = pending.pending_command_id().unwrap().0;
            choose_green(&mut pending, &mut next);
            assert_eq!(power(&pending, B, BEAR), opposing_power);
        }
    }
    choose_green(&mut game, &mut id);
    let land = object_in(&game, Some(A), ZoneKind::Hand, FOREST);
    committed(&submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::PlayLand { object: land },
    ));
    for viewer in [A, B] {
        let forged = root_with_graph(&game, viewer, |graph| {
            let chosen = graph
                .battlefield
                .iter_mut()
                .flat_map(|row| &mut row.designations)
                .find(|row| row.kind == CHOSEN_COLOR_DESIGNATION)
                .unwrap();
            chosen.slot = 1;
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
        let mut own = root(&game, viewer).unwrap();
        assert_eq!(power(&own, A, CRAB), 1);
        assert_eq!(power(&own, B, BEAR), opposing_power);
        let mut next = 1;
        check_tap(&mut own, &mut next, A, artifact, 2);
        let mut other = root(&game, viewer).unwrap();
        let mut next = 1;
        committed(&pass(&mut other, &mut next));
        check_tap(&mut other, &mut next, B, artifact, opposing_mana);
    }
    cast_bear(&mut game, &mut id, opposing_power);
}
