//! A delayed choice is made at upkeep. Each reconstructed position continues
//! from its own object handles, including payment and the declaration steps.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_content_magic::{BasicLandType, LandType};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SLUG: &str = "1ce7f356-1f9b-44dc-9b05-f7b1ecc5d755";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("giant_slug.jsonl"));
    let mut cards = Vec::new();
    let mut add = |owner, oracle, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    add(A, SLUG, ZoneKind::Battlefield);
    add(B, BEAR, ZoneKind::Battlefield);
    add(B, FOREST, ZoneKind::Battlefield);
    for _ in 0..5 {
        add(A, MOUNTAIN, ZoneKind::Battlefield);
        for player in [A, B] {
            add(player, MOUNTAIN, ZoneKind::Library);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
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
        committed(&pass(&mut game, &mut id));
    }
    game
}

fn walks(game: &MagicEngine) -> Vec<LandType> {
    game.current_characteristics(permanent(game, SLUG))
        .unwrap()
        .landwalk_land_types
        .clone()
}

fn register(game: &mut MagicEngine, id: &mut u64) {
    let source = permanent(game, SLUG);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let outcome = issued(game, id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let pending = game.pending_command_id().unwrap();
        committed(&issued_payment(game, &payment, pending));
        *id = pending.0 + 1;
    } else {
        committed(&outcome);
    }
    committed(&pass(game, id));
    committed(&pass(game, id));
    assert!(game.open_decision().is_none());
    assert!(walks(game).is_empty());
}

fn attackers(attackers: Vec<ObjectId>, defender: PlayerId) -> MagicCommand {
    MagicCommand::DeclareAttackers {
        attackers,
        defender,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    }
}

// Advance through both empty combats and stop as the upkeep ability resolves.
fn wait_for_choice(game: &mut MagicEngine, id: &mut u64) {
    let mut combats = 0;
    for _ in 0..80 {
        if game.pending_value_decision().is_some() {
            let context = game.state().active_flow_context().unwrap();
            assert_eq!(context.flow().turn.step, Some(StepKind::Upkeep));
            assert_eq!(combats, 2);
            assert!(walks(game).is_empty());
            return;
        }
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if matches!(flow.priority, PriorityState::Window { .. }) {
            let outcome = pass(game, id);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
                ),
                "{outcome:?}"
            );
        } else {
            assert_eq!(flow.turn.step, Some(StepKind::DeclareAttackers));
            let (actor, defender) = [(A, B), (B, A)][combats];
            committed(&issued(game, id, actor, &attackers(Vec::new(), defender)));
            combats += 1;
        }
    }
    panic!("missing upkeep decision");
}

fn answer(game: &mut MagicEngine, land: BasicLandType) -> u64 {
    let pending = game.pending_value_decision().unwrap();
    assert_eq!(pending.authority, A);
    assert_eq!(
        pending.candidates,
        BasicLandType::ALL.map(DecisionValue::BasicLandType)
    );
    let mut id = game.pending_command_id().unwrap().0;
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: DecisionValue::BasicLandType(land),
    };
    committed(&issued(game, &mut id, A, &command));
    assert_eq!(walks(game), [LandType::from(land)]);
    id
}

fn declaration(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..24 {
        let context = game.state().active_flow_context().unwrap();
        if !matches!(context.flow().priority, PriorityState::Window { .. }) {
            assert_eq!(context.flow().turn.step, Some(step));
            return;
        }
        committed(&pass(game, id));
    }
    panic!("missing combat declaration");
}

fn block(game: &mut MagicEngine, id: &mut u64, evades: bool) {
    declaration(game, id, StepKind::DeclareAttackers);
    let attacker = permanent(game, SLUG);
    committed(&issued(game, id, A, &attackers(vec![attacker], B)));
    declaration(game, id, StepKind::DeclareBlockers);
    let blocker = permanent(game, BEAR);
    let command = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment { blocker, attacker }],
    };
    if evades {
        let before = game.state().canonical_hash();
        let outcome = submit(game, id, B, command);
        assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
        assert_eq!(before, game.state().canonical_hash());
        // Rejected input still binds this command ID to the first declaration.
        *id += 1;
        let none = MagicCommand::DeclareBlockers { blocks: Vec::new() };
        committed(&issued(game, id, B, &none));
    } else {
        committed(&issued(game, id, B, &command));
    }
}

#[test]
fn upkeep_choice_and_block_in_both_recipient_roots() {
    let initial = fixture();
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("initial position");
        let mut id = 100;
        register(&mut game, &mut id);
        let mut scheduled = root(&game, viewer).expect("registered source");
        wait_for_choice(&mut scheduled, &mut id);
        for seat in [A, B] {
            view_roundtrip_and_root(&scheduled, seat, "landwalk", "upkeep");
        }
        let choosing = root(&scheduled, A).expect("chooser continuation");
        for land in BasicLandType::ALL {
            let mut branch = choosing.clone();
            let mut next = answer(&mut branch, land);
            let mut resolved = root(&branch, viewer).expect("resolved landwalk");
            assert_eq!(walks(&resolved), [LandType::from(land)]);
            block(&mut resolved, &mut next, land == BasicLandType::Forest);
        }
    }
}
