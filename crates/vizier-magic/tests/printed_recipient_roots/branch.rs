//! Printed Branch of Vitu-Ghazi's turn-up mana choice survives recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    Color, DecisionValue, ManaExpiry, ManaKind, ObjectReference, PhaseKind, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BRANCH: &str = "7a30316b-dcd5-4a4b-b959-eecde7ca92e7";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SOURCE: &str = include_str!("branch-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (BRANCH, A, ZoneKind::Hand),
        (GROWTH, A, ZoneKind::Hand),
        (BEARS, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 6));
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
        MatchId([157; 16]),
        [157; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn disguise_ordinal(game: &MagicEngine) -> u32 {
    let definition = game.card_pack().id_for_oracle(BRANCH).unwrap();
    let disguise = game
        .card_pack()
        .catalog()
        .registries
        .mechanics
        .id_for("disguise")
        .unwrap();
    game.card_pack()
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.mechanic == disguise)
        .expect("printed Disguise mechanic")
        .ordinal
}

fn use_disguise(game: &mut MagicEngine, id: &mut u64, source: vizier_core::ObjectId) {
    let ability_ordinal = disguise_ordinal(game);
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    );
    finish_payment(game, id, outcome);
}

fn resolve_to_color_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "face-up trigger priority: {outcome:?}"
        );
    }
    panic!("Branch face-up trigger must ask its controller for a color");
}

fn choose_green(game: &mut MagicEngine, id: &mut u64) {
    let choice = game.pending_value_decision().expect("color choice");
    assert_eq!(choice.player, A);
    assert_eq!(choice.authority, A);
    assert_eq!(choice.candidates.len(), 5);
    assert!(
        choice
            .candidates
            .contains(&DecisionValue::Color(Color::Green))
    );
    *id = game.pending_command_id().unwrap().0;
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Color(Color::Green),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn assert_branch_mana(game: &MagicEngine, expected: i64) {
    let branch = object_in(game, None, ZoneKind::Battlefield, BRANCH);
    let mana = &game.state().root_instance().players[&A].mana;
    assert_eq!(
        mana.iter().map(|unit| unit.amount.get()).sum::<i64>(),
        expected
    );
    assert!(mana.iter().all(|unit| {
        unit.kind == ManaKind::Green
            && unit.source == ObjectReference::Live(branch)
            && unit.expires == ManaExpiry::Turn
    }));
}

fn advance_to_beginning_of_combat(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..4 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::Combat && turn.step == Some(StepKind::BeginningOfCombat) {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("two priority passes should advance to beginning of combat");
}

fn cast_growth(game: &mut MagicEngine, id: &mut u64) {
    let bears = object_in(game, None, ZoneKind::Battlefield, BEARS);
    let growth = object_in(game, Some(A), ZoneKind::Hand, GROWTH);
    let targets = match submit(game, id, A, MagicCommand::CastSpell { object: growth }) {
        MagicOutcome::Suspended(targets) => targets,
        other => panic!("Giant Growth target: {other:?}"),
    };
    let outcome = submit(
        game,
        id,
        A,
        targets
            .choose_single(vizier_magic_wire::Target::Object(bears))
            .unwrap(),
    );
    finish_payment(game, id, outcome);
    resolve(game, id);
    let characteristics = game.current_characteristics(bears).unwrap();
    assert_eq!(characteristics.power.unwrap().get(), 5);
    assert_eq!(characteristics.toughness.unwrap().get(), 5);
}

#[test]
fn printed_branch_turn_up_color_and_turn_mana_survive_independent_root() {
    let (mut live, mut live_id) = fixture();
    tap_mana(&mut live, &mut live_id, A, PLAINS, 3);
    let branch = object_in(&live, Some(A), ZoneKind::Hand, BRANCH);
    use_disguise(&mut live, &mut live_id, branch);
    resolve(&mut live, &mut live_id);

    let face_down = object_in(&live, None, ZoneKind::Battlefield, BRANCH);
    tap_mana(&mut live, &mut live_id, A, PLAINS, 3);
    use_disguise(&mut live, &mut live_id, face_down);
    resolve_to_color_choice(&mut live, &mut live_id);

    for viewer in [A, B] {
        view_roundtrip_and_root(&live, viewer, "Branch of Vitu-Ghazi", "color choice");
    }
    let mut independent = root(&live, A).expect("turn-up controller root");
    let pending = independent
        .pending_value_decision()
        .expect("reconstructed color choice");
    assert_eq!(pending.authority, A);
    assert_eq!(pending.candidates.len(), 5);
    assert!(
        pending
            .candidates
            .contains(&DecisionValue::Color(Color::Green))
    );
    assert!(matches!(
        root(&live, B),
        Err(SimulationError::IncompleteKnowledge)
    ));

    let mut independent_id = independent.pending_command_id().unwrap().0;
    choose_green(&mut independent, &mut independent_id);
    choose_green(&mut live, &mut live_id);
    assert_branch_mana(&live, 2);
    assert_branch_mana(&independent, 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&live, viewer, "Branch of Vitu-Ghazi", "two green mana");
        view_roundtrip_and_root(
            &independent,
            viewer,
            "Branch of Vitu-Ghazi",
            "independent two green mana",
        );
    }

    advance_to_beginning_of_combat(&mut live, &mut live_id);
    advance_to_beginning_of_combat(&mut independent, &mut independent_id);
    assert_branch_mana(&live, 2);
    assert_branch_mana(&independent, 2);

    cast_growth(&mut live, &mut live_id);
    cast_growth(&mut independent, &mut independent_id);
    assert_branch_mana(&live, 1);
    assert_branch_mana(&independent, 1);
}
