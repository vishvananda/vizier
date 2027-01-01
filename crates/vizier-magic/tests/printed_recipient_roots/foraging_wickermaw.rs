//! A converter may be paid directly or while paying for a spell.
use crate::common::{advance_quietly, issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_content_magic::ManaColor;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, SimulationError, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MAW: &str = "11ceb2db-021e-422d-976e-7bfe3b67a8aa";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("foraging_wickermaw.jsonl"));
    let mut rows = vec![
        (MAW, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([131; 16]),
        [131; 32],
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
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    // Setup puts the creature onto the battlefield. Resolve its entry
    // trigger before testing the mana ability or advancing the turn.
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let look = pass(&mut game, &mut id);
    assert!(
        matches!(look, MagicOutcome::SuspendedObjectGroup(_)),
        "{look:?}"
    );
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!(
        (choice.authority, choice.maximum, choice.candidates.len()),
        (A, 1, 1)
    );
    let keep = choice.choose(Vec::new()).unwrap();
    id = game.pending_command_id().unwrap().0;
    let kept = issued(&mut game, &mut id, A, &keep);
    assert!(matches!(kept, MagicOutcome::Committed(_)), "{kept:?}");
    (game, id)
}

fn source(game: &MagicEngine) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, MAW)
}

fn activate(game: &MagicEngine, kind: ManaKind) -> MagicCommand {
    MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: source(game),
            ability_ordinal: 1,
            mana_kind: Some(kind.into()),
            counters_removed: None,
            sacrifice: None,
        },
    }
}

fn colors(game: &MagicEngine) -> u8 {
    game.current_characteristics(source(game))
        .unwrap()
        .colors
        .bits()
}

fn pool(game: &MagicEngine) -> &[vizier_magic_wire::state::ManaUnit] {
    &game.state().active_instance().players.get(&A).unwrap().mana
}

fn check_roots(game: &MagicEngine, expected: ManaColor) {
    assert_eq!(colors(game), expected.runtime_bit());
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("independent recipient root");
        assert_eq!(colors(&copy), expected.runtime_bit());
    }
}

fn pay(game: &mut MagicEngine) -> u64 {
    let id = game.pending_command_id().unwrap();
    let offer = game.pending_payment().unwrap();
    assert!(matches!(
        issued_payment(game, &offer, id),
        MagicOutcome::Committed(_)
    ));
    id.0 + 1
}

fn check_wait(game: &MagicEngine, expected: ManaColor) {
    assert_eq!(colors(game), 0);
    assert!(matches!(
        root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut payer = root(game, A).expect("payer reconstructs its payment");
    assert_eq!(colors(&payer), 0);
    pay(&mut payer);
    assert_eq!(colors(&payer), expected.runtime_bit());
}

#[test]
fn direct_color_survives_payment_and_expires_with_activation_limit() {
    let (mut game, mut id) = setup();
    check_roots(&game, ManaColor::Colorless);
    let request = activate(&game, ManaKind::Green);
    let MagicOutcome::SuspendedPayment(offer) = issued(&mut game, &mut id, A, &request) else {
        panic!("pay the activation's generic mana")
    };
    assert!(offer.sources.iter().all(|a| a.source != source(&game)));
    check_wait(&game, ManaColor::Green);
    id = pay(&mut game);
    check_roots(&game, ManaColor::Green);
    assert_eq!(pool(&game).len(), 1);
    assert_eq!(pool(&game)[0].kind, ManaKind::Green);
    assert_eq!(pool(&game)[0].amount.get(), 1);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        let other = activate(&copy, ManaKind::Black);
        assert!(
            copy.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &other,
            )
            .is_err()
        );
    }
    let mut saw_second_main = false;
    for _ in 0..64 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PostcombatMain && !saw_second_main {
            saw_second_main = true;
            check_roots(&game, ManaColor::Green);
            assert!(pool(&game).is_empty());
        }
        if turn.normal_turn_player == B && turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        let step = advance_quietly(&mut game, &mut id);
        assert!(matches!(step, MagicOutcome::Committed(_)), "{step:?}");
    }
    assert!(saw_second_main);
    check_roots(&game, ManaColor::Colorless);
    assert!(pool(&game).is_empty());
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let next = activate(&game, ManaKind::White);
    assert!(matches!(
        issued(&mut game, &mut id, A, &next),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut game);
    check_roots(&game, ManaColor::White);
}

#[test]
fn cancelled_payment_does_not_change_color_or_consume_the_activation() {
    let (mut game, mut id) = setup();
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    let request = activate(&game, ManaKind::Green);
    let MagicOutcome::SuspendedPayment(offer) = issued(&mut game, &mut id, A, &request) else {
        panic!("activation payment")
    };
    // The floating blue could pay for a second conversion. The ability
    // already being activated must still be absent from its own offers.
    assert!(offer.sources.iter().all(|a| a.source != source(&game)));
    let cancel = MagicCommand::ChoosePayment {
        decision_id: offer.id,
        decision_revision: offer.expected_revision,
        choice: ManaPaymentChoice::Cancel,
    };
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, A, &cancel),
        MagicOutcome::DecisionAborted
    ));
    id += 1;
    check_roots(&game, ManaColor::Colorless);
    assert_eq!(pool(&game)[0].kind, ManaKind::Blue);
    let next = activate(&game, ManaKind::Black);
    assert!(matches!(
        issued(&mut game, &mut id, A, &next),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut game);
    check_roots(&game, ManaColor::Black);
}

#[test]
fn recipient_payment_converts_blue_to_red_before_spending_it() {
    let (mut game, mut id) = setup();
    let object = object_in(&game, Some(A), ZoneKind::Hand, SHOCK);
    let MagicOutcome::Suspended(targets) =
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("choose Shock target")
    };
    let target = targets.choose_single(Target::Player(B)).unwrap();
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, A, &target),
        MagicOutcome::SuspendedPayment(_)
    ));
    check_wait(&game, ManaColor::Red);
    id = pay(&mut game);
    check_roots(&game, ManaColor::Red);
    assert!(pool(&game).is_empty());
    resolve(&mut game, &mut id);
    let opponent = game.state().active_instance().players.get(&B).unwrap();
    assert_eq!(opponent.life.get(), 18);
    check_roots(&game, ManaColor::Red);
}
