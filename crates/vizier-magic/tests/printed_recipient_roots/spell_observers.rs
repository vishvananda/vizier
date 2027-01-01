//! Helpers for printed spell observers. All continuations start from
//! recipient-local objects, action offers and payment decisions.
use crate::{common, knight};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticTriggerCapture,
    Target,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(crate) fn fixture(
    source: &str,
    rows: &[(&str, PlayerId, ZoneKind)],
) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
    let mut rows = rows.to_vec();
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((MEMNITE, owner, ZoneKind::Library), 3));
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
    let game = MagicEngine::new_puzzle(
        MatchId([92; 16]),
        [92; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (game, 1)
}

pub(crate) fn cast(
    game: &mut MagicEngine,
    id: &mut u64,
    actor: PlayerId,
    oracle: &str,
    target: Option<Target>,
) {
    let object = knight::object_in(game, Some(actor), ZoneKind::Hand, oracle);
    let mut outcome = common::issued(game, id, actor, &MagicCommand::CastSpell { object });
    if let Some(target) = target {
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("expected a target offer");
        };
        *id = game.pending_command_id().unwrap().0;
        outcome = common::issued(game, id, actor, &choice.choose_single(target).unwrap());
    }
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let command = game.pending_command_id().unwrap();
        committed(&common::issued_payment(game, payment, command));
        *id = command.0 + 1;
    } else {
        committed(&outcome);
    }
}

pub(crate) fn life(game: &MagicEngine) -> [i64; 2] {
    let players = &game.state().active_instance().players;
    [A, B].map(|player| players.get(&player).unwrap().life.get())
}

/// Rebinding to the other valid player must fail even if the references
/// otherwise have the required types and both players are visible.
pub(crate) fn check_actor(game: &MagicEngine, actor: PlayerId, expected_life: [i64; 2]) {
    for viewer in [A, B] {
        let mut local = knight::root(game, viewer).unwrap();
        let mut id = 900;
        assert_eq!(life(&local), life(game));
        knight::resolve(&mut local, &mut id);
        assert_eq!(life(&local), expected_life);
        let forged = knight::root_with_graph(game, viewer, |graph| {
            let trigger = graph
                .stack
                .last_mut()
                .unwrap()
                .references
                .triggered
                .as_mut()
                .unwrap();
            assert_eq!(trigger.captures[0], SemanticTriggerCapture::Player(actor));
            trigger.captures[0] = SemanticTriggerCapture::Player(if actor == A { B } else { A });
        });
        assert!(forged.is_err());
    }
}

pub(crate) const THIRD: PlayerId = PlayerId(3);
pub(crate) const RUBY: &str = "ed85fa82-e4fa-434b-92a8-36b6075708d1";

/// A free-for-all with authored opening hands and enough cards to draw.
pub(crate) fn multiplayer(source: &str, hands: [&[&str]; 3]) -> MagicEngine {
    use vizier_magic_wire::state::{PlayerTopology, SeatId, TopologyDescriptor};

    let pack = common::wire_pack(source);
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20.into());
    topology.players.push(PlayerTopology {
        seat: SeatId(2),
        player: THIRD,
        starting_life: 20.into(),
    });
    let decks = [A, B, THIRD]
        .into_iter()
        .zip(hands)
        .map(|(player, hand)| {
            let deck = [MEMNITE, MEMNITE]
                .into_iter()
                .chain(hand.iter().copied())
                .map(|oracle| pack.id_for_oracle(oracle).unwrap())
                .collect();
            (player, deck)
        })
        .collect();
    MagicEngine::new_with_topology(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &topology,
        decks,
        hands[0].len(),
    )
    .unwrap()
}

pub(crate) fn resolve_three(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..3 {
        committed(&common::pass(game, id));
    }
}

pub(crate) fn next_main(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..80 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        committed(&common::advance_quietly(game, id));
    }
    panic!("expected a first main phase");
}
