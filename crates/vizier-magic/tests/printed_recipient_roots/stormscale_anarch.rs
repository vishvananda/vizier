//! A random cost creates no hand choice. Only the public result of payment
//! follows the activated ability through either recipient's reconstruction.
use crate::common::{issued, issued_payment, region, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CardPack, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    PuzzleCard, PuzzleSetup, SemanticObjectReference, SemanticReferenceTarget, SimulationError,
    Target,
};

const SOURCE: &str = include_str!("stormscale_anarch.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ANARCH: &str = "819a7235-b61a-49d7-a0ad-3d8bbf83091e";
const WOLF: &str = "a35c2e20-eb90-4132-b65f-be1fcb569819";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn fixture(pack: &CardPack, hand: &[&str]) -> MagicEngine {
    let mut rows = vec![
        (ANARCH, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Library),
        (BOLT, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    rows.extend(hand.iter().map(|card| (*card, A, ZoneKind::Hand)));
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
    MagicEngine::new_puzzle(
        MatchId([76; 16]),
        [76; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn activate(game: &MagicEngine) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, ANARCH),
            ability_ordinal: 0,
        },
    }
}

fn target(game: &mut MagicEngine, creature: bool) {
    let chosen = if creature {
        Target::Object(object_in(game, None, ZoneKind::Battlefield, CRAB))
    } else {
        Target::Player(B)
    };
    let command = game
        .pending_target_decision()
        .unwrap()
        .choose_single(chosen)
        .unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
}

fn pay(game: &mut MagicEngine) {
    let payment = game.pending_payment().unwrap();
    assert_eq!(payment.player, A);
    assert!(payment.sacrifices.is_empty());
    let id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, id),
        MagicOutcome::Committed(_)
    ));
}

fn amount(game: &MagicEngine) -> i64 {
    let cards = region(game, A, ZoneKind::Graveyard);
    assert_eq!(cards.len(), 1);
    let paid = game
        .state()
        .active_object(cards[0])
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .card_definition()
        .unwrap();
    if Some(paid) == game.card_pack().id_for_oracle(WOLF) {
        4
    } else {
        assert_eq!(Some(paid), game.card_pack().id_for_oracle(BOLT));
        2
    }
}

fn check_damage(game: &MagicEngine, creature: bool, damage: i64) {
    let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
    let ObjectRole::Permanent(state) = &game.state().active_object(crab).unwrap().role else {
        panic!("creature must survive the damage")
    };
    assert_eq!(state.damage.marked.get(), if creature { damage } else { 0 });
    assert_eq!(
        game.state().active_instance().players[&B].life.get(),
        if creature { 20 } else { 20 - damage }
    );
}

fn resolve(game: &mut MagicEngine, creature: bool, damage: i64) {
    let mut id = 1001;
    for player in [A, B] {
        assert!(matches!(
            issued(game, &mut id, player, &MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    check_damage(game, creature, damage);
}

fn check_stack(game: &mut MagicEngine, creature: bool, hand_size: usize) {
    let damage = amount(game);
    check_damage(game, creature, 0);
    assert_eq!(region(game, A, ZoneKind::Hand).len(), hand_size - 1);
    for viewer in [A, B] {
        let mut copy = root_with_graph(game, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            assert_eq!(
                graph.recipient_hand.len(),
                if viewer == A { hand_size - 1 } else { 0 }
            );
            let [entry] = graph.stack.as_slice() else {
                panic!("one activated ability")
            };
            let mut public = graph.zones.iter().flat_map(|zone| &zone.cards);
            let paid = public.next().unwrap();
            assert!(public.next().is_none());
            assert_eq!(
                entry.references.ordered,
                [SemanticReferenceTarget::Object(
                    SemanticObjectReference::Present(paid.handle,)
                )]
            );
        })
        .expect("public payment binds in both independent roots");
        assert_eq!(amount(&copy), damage);
        resolve(&mut copy, creature, damage);
    }
    if hand_size > 1 {
        let forged = root_with_graph(game, A, |graph| {
            let kept = graph.recipient_hand[0].handle;
            graph.stack[0].references.ordered[0] =
                SemanticReferenceTarget::Object(SemanticObjectReference::Present(kept));
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    }
    resolve(game, creature, damage);
    for viewer in [A, B] {
        check_damage(&root(game, viewer).unwrap(), creature, damage);
    }
}

fn private_wait(game: &MagicEngine, hand_size: usize) {
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.visible_other_hands.is_empty());
        assert!(graph.recipient_hand.is_empty());
        assert!(graph.pending_targets.is_none());
        assert!(graph.pending_payment.is_none());
    });
    match observer {
        Ok(copy) => {
            assert!(copy.pending_target_decision().is_none());
            assert!(copy.pending_payment().is_none());
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("unexpected private wait error {error:?}"),
    }
    assert_eq!(region(game, A, ZoneKind::Hand).len(), hand_size);
    assert!(region(game, A, ZoneKind::Graveyard).is_empty());
}

#[test]
fn random_discard_decides_damage_on_both_recipient_roots() {
    let pack = wire_pack(SOURCE);
    for (hand, creature) in [
        (vec![BOLT], false),
        (vec![WOLF], false),
        (vec![WOLF], true),
        (vec![BOLT, WOLF], true),
        (vec![WOLF, BOLT], false),
    ] {
        let mut game = fixture(&pack, &hand);
        for viewer in [A, B] {
            let copy = root_with_graph(&game, viewer, |graph| {
                assert!(graph.visible_other_hands.is_empty());
                assert_eq!(
                    graph.recipient_hand.len(),
                    if viewer == A { hand.len() } else { 0 }
                );
            })
            .unwrap();
            check_damage(&copy, creature, 0);
        }
        let command = activate(&game);
        let mut id = 1;
        assert!(matches!(
            issued(&mut game, &mut id, A, &command),
            MagicOutcome::Suspended(_)
        ));
        private_wait(&game, hand.len());
        let mut targeting = root(&game, A).unwrap();
        target(&mut targeting, creature);
        pay(&mut targeting);
        let damage = amount(&targeting);
        resolve(&mut targeting, creature, damage);

        target(&mut game, creature);
        private_wait(&game, hand.len());
        let mut paying = root_with_graph(&game, A, |graph| {
            let pending = graph.pending_payment.as_ref().unwrap();
            assert!(pending.offered_sacrifices.is_empty());
            assert!(pending.announcement.ordered.is_empty());
        })
        .unwrap();
        pay(&mut paying);
        let damage = amount(&paying);
        resolve(&mut paying, creature, damage);
        pay(&mut game);
        check_stack(&mut game, creature, hand.len());
    }
}

#[test]
fn empty_hand_rejects_random_discard_before_targeting() {
    let game = fixture(&wire_pack(SOURCE), &[]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let command = activate(&copy);
        let before = copy.state().clone();
        let mut id = 1;
        assert!(matches!(
            submit(&mut copy, &mut id, A, command),
            MagicOutcome::Rejected(CommandRejection::CannotPay)
        ));
        assert_eq!(copy.state(), &before);
        assert!(copy.pending_target_decision().is_none());
        assert!(copy.pending_payment().is_none());
    }
}
