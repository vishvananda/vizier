//! The permission is consumed by one cast, with an independent destination test.
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const THIEF: &str = "72a9a85d-7cfc-4b3c-82db-9d35be6c0982";
const REVITALIZE: &str = "b1385b03-cb4b-4812-857f-7421f1df39af";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const COUNTER: &str = "cc187110-1148-4090-bbb8-e205694a39f5";

fn offer() -> MagicEngine {
    let pack = wire_pack(include_str!("offered_spell_destination.jsonl"));
    let mut rows = vec![
        (THIEF, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
        (COUNTER, B, ZoneKind::Hand),
        (REVITALIZE, A, ZoneKind::Graveyard),
        (MEMNITE, A, ZoneKind::Graveyard),
        (BEAR, A, ZoneKind::Graveyard),
        (MEMNITE, B, ZoneKind::Graveyard),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([117; 16]),
        [117; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for viewer in [A, B] {
        root(&game, viewer).expect("initial root");
    }
    let mut id = 1;
    for _ in 0..24 {
        let flow = game.state().active_flow_context().unwrap();
        if !matches!(flow.flow().priority, PriorityState::Window { .. }) {
            assert_eq!(flow.flow().turn.step, Some(StepKind::DeclareAttackers));
            break;
        }
        assert!(matches!(
            &pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let attacker = object_in(&game, None, ZoneKind::Battlefield, THIEF);
    let command = MagicCommand::DeclareAttackers {
        attackers: vec![attacker],
        attacker_defenders: vec![],
        defender: B,
        bands: vec![],
    };
    assert!(matches!(
        &issued(&mut game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        &pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let result = pass(&mut game, &mut id);
    assert!(
        matches!(
            &result,
            MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::Committed(_)
        ),
        "{result:?}"
    );
    assert_eq!(game.pending_object_choice_decision().unwrap().player, A);
    game
}

fn private_wait(game: &MagicEngine) {
    let other = root_with_graph(game, B, |graph| {
        assert!(graph.pending);
        assert!(graph.draw_cast_source.is_none());
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.pending_payment.is_none());
    });
    assert!(matches!(
        other,
        Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
    ));
}

fn cast(game: &mut MagicEngine, oracle: &str) {
    let choice = game.pending_object_choice_decision().unwrap();
    assert_eq!(choice.candidates.len(), 2);
    let card = |owner, name| object_in(game, Some(owner), ZoneKind::Graveyard, name);
    assert!(choice.choose(card(A, BEAR)).is_none());
    assert!(choice.choose(card(B, MEMNITE)).is_none());
    let command = choice.choose(card(A, oracle)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let result = issued(game, &mut id, A, &command);
    if matches!(&result, MagicOutcome::SuspendedPayment(_)) {
        private_wait(game);
        let mut rebuilt = root(game, A).expect("payment root");
        let payment = rebuilt.pending_payment().unwrap();
        let transaction = rebuilt.pending_command_id().unwrap();
        assert!(matches!(
            &issued_payment(&mut rebuilt, &payment, transaction),
            MagicOutcome::Committed(_)
        ));
        object_in(&rebuilt, None, ZoneKind::Stack, oracle);
        let payment = game.pending_payment().unwrap();
        let transaction = game.pending_command_id().unwrap();
        assert!(matches!(
            &issued_payment(game, &payment, transaction),
            MagicOutcome::Committed(_)
        ));
    } else {
        assert!(matches!(&result, MagicOutcome::Committed(_)), "{result:?}");
    }
    object_in(game, None, ZoneKind::Stack, oracle);
}

#[test]
fn discounted_offer_exiles_only_the_instant_and_rejects_forged_membership() {
    let game = offer();
    private_wait(&game);
    assert!(
        root_with_graph(&game, A, |graph| {
            graph.draw_cast_source.as_mut().unwrap().drawn.pop();
        })
        .is_err()
    );
    let mut decision = root(&game, A).expect("offer root");
    cast(&mut decision, REVITALIZE);
    for viewer in [A, B] {
        let mut branch = root(&decision, viewer).expect("stack root");
        let mut id = 1000;
        let before = region(&branch, A, ZoneKind::Hand).len();
        resolve(&mut branch, &mut id);
        assert_eq!(region(&branch, A, ZoneKind::Hand).len(), before + 1);
        object_in(&branch, None, ZoneKind::Exile, REVITALIZE);
        object_in(&branch, Some(A), ZoneKind::Graveyard, MEMNITE);
        root(&branch, viewer).expect("destination root");
    }
    let mut declined = root(&game, A).unwrap();
    let cancel = declined.pending_object_choice_decision().unwrap().cancel();
    let mut id = declined.pending_command_id().unwrap().0;
    assert!(matches!(
        &issued(&mut declined, &mut id, A, &cancel),
        MagicOutcome::Committed(_)
    ));
    object_in(&declined, Some(A), ZoneKind::Graveyard, REVITALIZE);
    assert_eq!(region(&declined, A, ZoneKind::Graveyard).len(), 3);
}

#[test]
fn countering_an_offered_artifact_and_an_instant_uses_different_destinations() {
    let game = offer();
    for (spell, destination, owner) in [
        (MEMNITE, ZoneKind::Graveyard, Some(A)),
        (REVITALIZE, ZoneKind::Exile, None),
    ] {
        let mut branch = root(&game, A).unwrap();
        cast(&mut branch, spell);
        for viewer in [A, B] {
            let mut response = root(&branch, viewer).unwrap();
            let mut id = 2000;
            let target = object_in(&response, None, ZoneKind::Stack, spell);
            assert!(matches!(
                &pass(&mut response, &mut id),
                MagicOutcome::Committed(_)
            ));
            cast_target(&mut response, &mut id, B, COUNTER, target);
            resolve(&mut response, &mut id);
            object_in(&response, owner, destination, spell);
            object_in(&response, Some(B), ZoneKind::Graveyard, COUNTER);
        }
    }
}
