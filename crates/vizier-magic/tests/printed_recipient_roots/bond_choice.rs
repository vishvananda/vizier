//! Exercise a printed soulbond trigger through public recipient commands.
use crate::{common, knight};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const BOT: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
pub(crate) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(crate) const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

pub(crate) fn fixture(source: &str, field: &[&str], hand: &[&str]) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
    let card = |id: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards: Vec<_> = field
        .iter()
        .map(|id| card(id, A, ZoneKind::Battlefield))
        .collect();
    cards.extend(hand.iter().map(|id| card(id, A, ZoneKind::Hand)));
    cards.push(card(BEAR, B, ZoneKind::Battlefield));
    for owner in [A, B] {
        cards.extend(std::iter::repeat_n(card(BEAR, owner, ZoneKind::Library), 4));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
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
        committed(&common::pass(&mut game, &mut id));
    }
    for viewer in [A, B] {
        knight::root(&game, viewer).unwrap();
    }
    (game, id)
}

pub(crate) fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    knight::object_in(game, None, ZoneKind::Battlefield, oracle)
}

#[track_caller]
pub(crate) fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(crate) fn answer(game: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    *id = game.pending_command_id().unwrap().0;
    common::issued(game, id, A, command)
}

pub(crate) fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, victim: Option<&str>) {
    let object = knight::object_in(game, Some(A), ZoneKind::Hand, oracle);
    let mut outcome = common::issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some(victim) = victim {
        assert!(
            matches!(&outcome, MagicOutcome::Suspended(_)),
            "{outcome:?}"
        );
        let decision = game.pending_target_decision().unwrap();
        assert_eq!(decision.groups.len(), 1);
        let command = decision
            .choose_single(Target::Object(permanent(game, victim)))
            .unwrap();
        outcome = answer(game, id, &command);
    }
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let pending = game.pending_command_id().unwrap();
        committed(&common::issued_payment(
            game,
            payment,
            ClientCommandId(pending.0),
        ));
        *id = pending.0 + 1;
    } else {
        committed(&outcome);
    }
}

pub(crate) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    committed(&common::pass(game, id));
    committed(&common::pass(game, id));
}

/// The entering creature is the only candidate, and the other seat can
/// reconstruct the public offer without obtaining authority to accept it.
pub(crate) fn pair(game: &mut MagicEngine, id: &mut u64) {
    cast(game, id, BOT, None);
    resolve(game, id);
    for viewer in [A, B] {
        knight::root(game, viewer).unwrap();
    }
    committed(&common::pass(game, id));
    let outcome = common::pass(game, id);
    assert!(
        matches!(&outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let accept = |state: &mut MagicEngine, serial: &mut u64| {
        let entrant = permanent(state, BOT);
        let choice = state.pending_object_choice_decision().unwrap();
        assert_eq!(choice.authority, A);
        assert_eq!(choice.candidates, [entrant]);
        committed(&answer(state, serial, &choice.choose(entrant).unwrap()));
    };
    for viewer in [A, B] {
        let mut independent = knight::root(game, viewer).unwrap();
        let mut serial = 1;
        accept(&mut independent, &mut serial);
        knight::root_with_graph(&independent, viewer, |graph| {
            assert_eq!(graph.relations.len(), 1);
        })
        .unwrap();
        assert!(
            knight::root_with_graph(game, viewer, |graph| {
                let candidate = graph.pending_object_choice.as_mut().unwrap();
                candidate.candidates.push(candidate.candidates[0]);
            })
            .is_err()
        );
    }
    accept(game, id);
}
