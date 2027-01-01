//! The enchanted creature grants its controller the upkeep choice.
use crate::common::{issued, pass, region, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AURA: &str = "9a9664d7-2299-43dc-89b6-d74fe69e0e4a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(with_land: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("custody_battle.jsonl"));
    let card = |oracle: &str, owner, zone, attached_to| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    };
    let mut cards = vec![
        card(BEAR, B, ZoneKind::Battlefield, None),
        card(AURA, A, ZoneKind::Battlefield, Some(0)),
        card(MOUNTAIN, A, ZoneKind::Battlefield, None),
    ];
    if with_land {
        cards.push(card(FOREST, B, ZoneKind::Battlefield, None));
    }
    for player in [A, B] {
        for _ in 0..4 {
            cards.push(card(BEAR, player, ZoneKind::Library, None));
        }
    }
    MagicEngine::new_puzzle(
        MatchId([90; 16]),
        [90; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn controllers(game: &MagicEngine, expected: PlayerId) {
    for (oracle, player) in [(BEAR, expected), (AURA, A), (MOUNTAIN, A)] {
        let object = object_in(game, None, ZoneKind::Battlefield, oracle);
        assert_eq!(
            game.current_characteristics(object).unwrap().controller,
            Some(player)
        );
    }
}

fn stable(game: &MagicEngine, controller: PlayerId, paid: bool) {
    for copy in [game, &root(game, A).unwrap(), &root(game, B).unwrap()] {
        controllers(copy, controller);
        assert!(region(copy, A, ZoneKind::Graveyard).is_empty());
        let grave = region(copy, B, ZoneKind::Graveyard);
        assert_eq!(grave.len(), usize::from(paid));
        if paid {
            assert_eq!(
                grave[0],
                object_in(copy, Some(B), ZoneKind::Graveyard, FOREST)
            );
        }
    }
}

// A concealed decision exports no independently resumable observer root.
// A public one keeps its original authority in the other player's root.
fn observer(game: &MagicEngine, viewer: PlayerId, actor: PlayerId) {
    let mut concealed = false;
    let copy = root_with_graph(game, viewer, |graph| {
        concealed = graph.is_private_wait_for(viewer);
        assert_eq!(graph.decision_control.unwrap().authority, actor);
    });
    if concealed {
        assert!(matches!(copy, Err(SimulationError::IncompleteKnowledge)));
    } else {
        let copy = copy.unwrap();
        controllers(&copy, actor);
        if let Some(targets) = copy.pending_target_decision() {
            assert_eq!(targets.authority, actor);
        } else {
            assert_eq!(
                copy.pending_object_choice_decision().unwrap().authority,
                actor
            );
        }
    }
}

fn upkeep(game: &mut MagicEngine, id: &mut u64, active: PlayerId, next: PlayerId) {
    for _ in 0..48 {
        let flow = game.state().active_flow_context().unwrap();
        let outcome = if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && matches!(flow.flow().priority, PriorityState::Unavailable)
        {
            submit(
                game,
                id,
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: next,
                    bands: Vec::new(),
                },
            )
        } else {
            pass(game, id)
        };
        assert!(matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ));
        if let Some(target) = game.pending_target_decision() {
            assert_eq!((target.player, target.authority), (next, next));
            assert!(target.choose_single(Target::Player(active)).is_some());
            assert!(target.choose_single(Target::Player(next)).is_none());
            assert!(target.decline().is_none());
            observer(game, active, next);
            return;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    panic!("expected the creature's upkeep trigger");
}

fn announce(game: &mut MagicEngine, player: PlayerId, opponent: PlayerId) -> u64 {
    let mut id = game.pending_command_id().unwrap().0;
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, player);
    let command = decision.choose_single(Target::Player(opponent)).unwrap();
    assert!(matches!(
        issued(game, &mut id, player, &command),
        MagicOutcome::Committed(_)
    ));
    stable(game, player, false);
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    id
}

fn answer(game: &mut MagicEngine, player: PlayerId, pay: bool) -> u64 {
    let mut id = game.pending_command_id().unwrap().0;
    let decision = game.pending_object_choice_decision().unwrap();
    let land = if player == B { FOREST } else { MOUNTAIN };
    let object = object_in(game, None, ZoneKind::Battlefield, land);
    assert_eq!((decision.player, decision.authority), (player, player));
    assert_eq!(decision.candidates, [object]);
    let command = if pay {
        decision.choose(object).unwrap()
    } else {
        decision.cancel()
    };
    assert!(matches!(
        issued(game, &mut id, player, &command),
        MagicOutcome::Committed(_)
    ));
    id
}

#[test]
fn sacrifice_or_pass_control_then_trigger_for_the_new_controller() {
    let mut game = fixture(true);
    stable(&game, B, false);
    let mut id = 1;
    upkeep(&mut game, &mut id, A, B);
    let mut independent = root(&game, B).unwrap();
    let mut resumed = announce(&mut independent, B, A);
    assert!(matches!(
        pass(&mut independent, &mut resumed),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    observer(&independent, A, B);
    let mut paid = root(&independent, B).unwrap();
    answer(&mut paid, B, true);
    stable(&paid, B, true);

    id = announce(&mut game, B, A);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let mut declined = root(&game, B).unwrap();
    answer(&mut declined, B, false);
    stable(&declined, A, false);
    id = answer(&mut game, B, false);
    stable(&game, A, false);

    upkeep(&mut game, &mut id, B, A);
    let mut second = root(&game, A).unwrap();
    id = announce(&mut second, A, B);
    assert!(matches!(
        pass(&mut second, &mut id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    observer(&second, B, A);
    let mut payer = root(&second, A).unwrap();
    answer(&mut payer, A, false);
    stable(&payer, B, false);
}

#[test]
fn no_land_of_the_payer_skips_only_the_sacrifice_question() {
    let mut game = fixture(false);
    let mut id = 1;
    upkeep(&mut game, &mut id, A, B);
    let mut payer = root(&game, B).unwrap();
    id = announce(&mut payer, B, A);
    assert!(matches!(
        pass(&mut payer, &mut id),
        MagicOutcome::Committed(_)
    ));
    stable(&payer, A, false);
}
