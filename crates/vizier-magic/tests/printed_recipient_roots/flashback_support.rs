//! Recipient continuations for temporary graveyard casting abilities.
use crate::{common, knight};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

pub(super) const A: PlayerId = PlayerId(1);
pub(super) const B: PlayerId = PlayerId(2);
pub(super) const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
pub(super) const RED: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(super) const BLUE: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

pub(super) fn puzzle(source: &str, layout: &[(&str, ZoneKind, u32)]) -> MagicEngine {
    let pack = common::wire_pack(source);
    let mut cards = vec![PuzzleCard {
        definition: pack.id_for_oracle(BLUE).unwrap(),
        owner: B,
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }];
    cards.extend(
        layout
            .iter()
            .map(|&(oracle, zone, plus_one_counters)| PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner: A,
                zone,
                tapped: false,
                plus_one_counters,
                attached_to: None,
            }),
    );
    MagicEngine::new_puzzle(
        MatchId([187; 16]),
        [187; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("first main phase")
}

pub(super) fn zone(game: &MagicEngine, kind: ZoneKind) -> Vec<ObjectId> {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(kind, None).unwrap())
        .unwrap()
        .to_vec()
}

pub(super) fn tapped(game: &MagicEngine, object: ObjectId) -> bool {
    let context = game.state().active_flow_context().unwrap();
    let ObjectRole::Permanent(state) = &context.object(object).unwrap().role else {
        panic!("expected a permanent");
    };
    state.tapped
}

pub(super) fn life(game: &MagicEngine) -> i64 {
    game.state()
        .active_flow_context()
        .unwrap()
        .instance()
        .players
        .get(&B)
        .unwrap()
        .life
        .get()
}

pub(super) fn roots(game: &MagicEngine) -> [MagicEngine; 2] {
    [A, B].map(|viewer| {
        let root = knight::root(game, viewer).expect("independent root at priority");
        assert_eq!(life(&root), life(game));
        for kind in [ZoneKind::Battlefield, ZoneKind::Stack, ZoneKind::Exile] {
            assert_eq!(zone(&root, kind).len(), zone(game, kind).len());
        }
        assert_eq!(
            common::region(&root, A, ZoneKind::Graveyard).len(),
            common::region(game, A, ZoneKind::Graveyard).len()
        );
        root
    })
}

/// The non-decider sees a public wait if the continuation is private.
pub(super) fn pending(game: &MagicEngine) -> MagicEngine {
    assert!(game.open_decision().is_some());
    let owner = knight::root(game, A).expect("controller continuation");
    assert!(owner.open_decision().is_some());
    match knight::root(game, B) {
        Ok(other) => assert_eq!(life(&other), life(game)),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("waiting player view failed: {error:?}"),
    }
    owner
}

pub(super) fn issue(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) {
    if let Some(current) = game.pending_command_id() {
        *id = current.0;
    }
    let outcome = common::issued(game, id, player, command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_))
            || game.open_decision().is_some()
                && !matches!(
                    outcome,
                    MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
                ),
        "issued command {command:?} returned {outcome:?}"
    );
}

pub(super) fn passes(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        let outcome = common::pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::Suspended(_)
                    | MagicOutcome::SuspendedValueChoice(_)
            ),
            "priority: {outcome:?}"
        );
        if game.open_decision().is_some() {
            break;
        }
    }
}

pub(super) fn attack(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let source = knight::object_in(game, None, ZoneKind::Battlefield, oracle);
    let flow = game.state().active_flow_context().unwrap().flow();
    assert_eq!(flow.turn.phase, PhaseKind::PrecombatMain);
    passes(game, id);
    passes(game, id);
    assert_eq!(
        game.state().active_flow_context().unwrap().flow().turn.step,
        Some(StepKind::DeclareAttackers)
    );
    issue(
        game,
        id,
        A,
        &MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![source],
            defender: B,
            bands: Vec::new(),
        },
    );
    roots(game);
}

pub(super) fn unblocked(game: &mut MagicEngine, id: &mut u64) {
    passes(game, id);
    issue(
        game,
        id,
        B,
        &MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    passes(game, id);
}

pub(super) fn grant(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let restored = pending(game);
    let graveyard = Some(A);
    let card = knight::object_in(&restored, graveyard, ZoneKind::Graveyard, oracle);
    let question = restored.pending_target_decision().unwrap();
    assert_eq!(question.authority, A);
    assert!(question.choose_single(Target::Object(card)).is_some());
    let island = knight::object_in(&restored, None, ZoneKind::Battlefield, BLUE);
    assert!(question.choose_single(Target::Object(island)).is_none());
    let card = knight::object_in(game, graveyard, ZoneKind::Graveyard, oracle);
    let command = game
        .pending_target_decision()
        .unwrap()
        .choose_single(Target::Object(card))
        .unwrap();
    issue(game, id, A, &command);
    assert_eq!(zone(game, ZoneKind::Stack).len(), 1);
    roots(game);
    passes(game, id);
    assert!(zone(game, ZoneKind::Stack).is_empty());
}

pub(super) fn payment(game: &mut MagicEngine, id: &mut u64, picks: &[ObjectId]) {
    let pending = game.pending_payment().expect("issued payment");
    let command_id = game.pending_command_id().unwrap();
    let result = if picks.is_empty() {
        common::issued_payment(game, &pending, command_id)
    } else {
        common::issued_payment_with_picks(game, &pending, command_id, picks)
    };
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "payment: {result:?}"
    );
    *id = command_id.0 + 1;
}

/// Run the same issued cast, targets and payment independently from
/// each recipient's root. Every object and prompt is rebound locally.
pub(super) fn cast_bolt(game: &mut MagicEngine, id: &mut u64, lands: usize) {
    let before = life(game);
    let initial_tapped = zone(game, ZoneKind::Battlefield)
        .into_iter()
        .filter(|&object| tapped(game, object))
        .count();
    let card = knight::object_in(game, Some(A), ZoneKind::Graveyard, BOLT);
    issue(game, id, A, &MagicCommand::CastSpell { object: card });
    let command = game
        .pending_target_decision()
        .unwrap()
        .choose_single(Target::Player(B))
        .unwrap();
    issue(game, id, A, &command);
    if lands > 0 {
        payment(game, id, &[]);
    }
    assert!(common::region(game, A, ZoneKind::Graveyard).is_empty());
    let spell = knight::object_in(game, None, ZoneKind::Stack, BOLT);
    assert_ne!(spell, card);
    let paid = zone(game, ZoneKind::Battlefield)
        .into_iter()
        .filter(|&object| tapped(game, object))
        .count();
    assert_eq!(paid, initial_tapped + lands);
    for mut root in roots(game) {
        let mut next = *id;
        passes(&mut root, &mut next);
        assert_eq!(life(&root), before - 3);
        knight::object_in(&root, None, ZoneKind::Exile, BOLT);
    }
    passes(game, id);
    assert_eq!(life(game), before - 3);
    knight::object_in(game, None, ZoneKind::Exile, BOLT);
    roots(game);
}
