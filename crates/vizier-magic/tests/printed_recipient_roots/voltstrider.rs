//! Paid spell offers over the record of one Vehicle (607.2a, 608.2g, 614.1a).
use crate::common::{
    issued, issued_payment, issued_payment_with_picks, pass, region, view_roundtrip_and_root,
    wire_pack,
};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const VEHICLE: &str = "e7b746c8-1b32-42ed-8328-4e16274209d8";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn board() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("voltstrider.jsonl"));
    let mut rows = vec![
        (VEHICLE, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Graveyard),
        (CRAB, A, ZoneKind::Graveyard),
        (SHOCK, A, ZoneKind::Graveyard),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((MEMNITE, player, ZoneKind::Library), 4));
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
        MatchId([96; 16]),
        [96; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..12 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PrecombatMain
            && context.flow().turn.step.is_none()
        {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main");
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "linked evidence", stage);
    }
}

fn collect(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, VEHICLE);
    let activate = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let outcome = issued(game, id, A, &activate);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    views(game, "evidence payment");
    for state in [&mut root(game, A).unwrap(), game] {
        let picks =
            [BOLT, CRAB, SHOCK].map(|name| object_in(state, Some(A), ZoneKind::Graveyard, name));
        let pay = state.pending_payment().unwrap();
        let command_id = state.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment_with_picks(state, &pay, command_id, &picks),
            MagicOutcome::Committed(_)
        ));
        *id = command_id.0 + 1;
        for (name, old) in [BOLT, CRAB, SHOCK].into_iter().zip(picks) {
            assert_ne!(old, object_in(state, None, ZoneKind::Exile, name));
        }
        resolve(state, id);
        let vehicle = object_in(state, None, ZoneKind::Battlefield, VEHICLE);
        assert_eq!(
            state
                .current_characteristics(vehicle)
                .unwrap()
                .power
                .unwrap()
                .get(),
            4
        );
    }
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..12 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.step == Some(StepKind::DeclareAttackers)
            && !matches!(context.flow().priority, PriorityState::Window { .. })
        {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    let source = object_in(game, None, ZoneKind::Battlefield, VEHICLE);
    let attack = MagicCommand::DeclareAttackers {
        attacker_defenders: vec![],
        attackers: vec![source],
        defender: B,
        bands: vec![],
    };
    let outcome = issued(game, id, A, &attack);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    views(game, "attack trigger");
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
}

fn select(game: &mut MagicEngine, name: &str) {
    let choice = game.pending_object_choice_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!(choice.candidates.len(), 2);
    let card = object_in(game, None, ZoneKind::Exile, name);
    let crab = object_in(game, None, ZoneKind::Exile, CRAB);
    assert!(!choice.candidates.contains(&crab));
    let command = choice.choose(card).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Suspended(_)), "{outcome:?}");
}

fn aim(game: &mut MagicEngine) {
    let targets = game.pending_target_decision().unwrap();
    let command = targets.choose_single(Target::Player(B)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
}

fn pay(game: &mut MagicEngine) -> u64 {
    let payment = game.pending_payment().unwrap();
    let id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, id),
        MagicOutcome::Committed(_)
    ));
    id.0 + 1
}

fn bottom(game: &MagicEngine, name: &str) {
    let card = object_in(game, Some(A), ZoneKind::Library, name);
    let library = region(game, A, ZoneKind::Library);
    assert!(library.len() > 1);
    assert_eq!(library.first(), Some(&card));
    object_in(game, None, ZoneKind::Exile, CRAB);
    object_in(
        game,
        None,
        ZoneKind::Exile,
        if name == SHOCK { BOLT } else { SHOCK },
    );
}

#[test]
fn linked_spell_offer_resumes_payment_and_keeps_the_destination_in_both_roots() {
    let (mut game, mut id) = board();
    views(&game, "before activation");
    collect(&mut game, &mut id);
    views(&game, "animated");
    attack(&mut game, &mut id);
    views(&game, "offer");
    let smaller = root_with_graph(&game, A, |graph| {
        let source = graph.draw_cast_source.as_mut().unwrap();
        source.drawn.pop().unwrap();
    });
    assert!(matches!(smaller, Err(SimulationError::InvalidObservation)));
    // A reconstructed chooser can take the other spell, announce a target
    // and pay from that root independently of the original game.
    let mut other = root(&game, A).unwrap();
    select(&mut other, SHOCK);
    aim(&mut other);
    let mut next = pay(&mut other);
    resolve(&mut other, &mut next);
    bottom(&other, SHOCK);

    select(&mut game, BOLT);
    views(&game, "targets");
    let mut targeting = root(&game, A).unwrap();
    aim(&mut targeting);
    aim(&mut game);
    views(&game, "spell payment");
    let mut paying = root(&game, A).unwrap();
    let mut next = pay(&mut paying);
    resolve(&mut paying, &mut next);
    bottom(&paying, BOLT);
    let mut next = pay(&mut game);
    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        let mut next = 200;
        resolve(&mut independent, &mut next);
        bottom(&independent, BOLT);
    }
    resolve(&mut game, &mut next);
    bottom(&game, BOLT);
    views(&game, "public bottom");
}
