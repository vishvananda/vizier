//! Printed graveyard alternative cost through issued actions and recipient roots.
use crate::common::{
    issued, issued_payment_with_picks, region, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ModeId, ObjectRole, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DARKNESS: &str = "69eeee95-cc69-41d1-833b-8895ef72df82";
const MYTHOS: &str = "16da72a3-d980-4dd8-99f2-8191cce00978";
const ASSASSIN: &str = "370c5e5f-709b-415b-9b65-3f224d6ef1c7";
const OFFENDER: &str = "4d1885d1-212e-47ae-865f-e6dc4148ddf2";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> MagicEngine {
    let darkness = r#"{"oracle_id":"69eeee95-cc69-41d1-833b-8895ef72df82","name":"Spinning Darkness","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Instant","oracle_text":"You may exile the top three black cards of your graveyard rather than pay this spell's mana cost.\nSpinning Darkness deals 3 damage to target nonblack creature. You gain 3 life.","keywords":[],"colors":["B"],"color_identity":["B"]}"#;
    let sources = [
        include_str!("mythos_of_nethroi-sources.jsonl"),
        include_str!("nightshade_assassin_sources.jsonl"),
        include_str!("eliminate-sources.jsonl"),
    ];
    let mut lines = vec![darkness];
    for (oracle, source) in [
        (MYTHOS, sources[0]),
        (ASSASSIN, sources[1]),
        (OFFENDER, sources[2]),
        (BEAR, sources[1]),
    ] {
        lines.push(source.lines().find(|line| line.contains(oracle)).unwrap());
    }
    let pack = wire_pack(&lines.join("\n"));
    // Puzzle setup moves each row to the top; the last graveyard row is top.
    let mut rows = vec![
        (DARKNESS, A, ZoneKind::Hand, 0),
        (DARKNESS, A, ZoneKind::Graveyard, 0),
        (MYTHOS, A, ZoneKind::Graveyard, 0),
        (BEAR, A, ZoneKind::Graveyard, 0),
        (ASSASSIN, A, ZoneKind::Graveyard, 0),
        (OFFENDER, A, ZoneKind::Graveyard, 0),
        (BEAR, B, ZoneKind::Battlefield, 2),
        (OFFENDER, B, ZoneKind::Battlefield, 0),
        (BEAR, B, ZoneKind::Hand, 0),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library, 0), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([184; 16]),
        [184; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn both(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "spinning-darkness", stage);
    }
}

fn payment_picks(game: &MagicEngine) -> [ObjectId; 3] {
    [OFFENDER, ASSASSIN, MYTHOS].map(|oracle| object_in(game, Some(A), ZoneKind::Graveyard, oracle))
}

fn paid(game: &MagicEngine) {
    for oracle in [MYTHOS, ASSASSIN, OFFENDER] {
        object_in(game, None, ZoneKind::Exile, oracle);
    }
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(
        flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
            .unwrap()
            .len(),
        3
    );
    assert_eq!(region(game, A, ZoneKind::Graveyard).len(), 2);
    object_in(game, Some(A), ZoneKind::Graveyard, DARKNESS);
    object_in(game, Some(A), ZoneKind::Graveyard, BEAR);
    object_in(game, None, ZoneKind::Stack, DARKNESS);
    assert_eq!(game.state().root_instance().players[&A].life.get(), 20);
}

fn resolved(game: &MagicEngine) {
    for oracle in [MYTHOS, ASSASSIN, OFFENDER] {
        object_in(game, None, ZoneKind::Exile, oracle);
    }
    assert_eq!(region(game, A, ZoneKind::Graveyard).len(), 3);
    object_in(game, Some(A), ZoneKind::Graveyard, BEAR);
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == bear).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("bear")
    };
    assert_eq!(permanent.damage.marked.get(), 3);
    assert_eq!(game.state().root_instance().players[&A].life.get(), 23);
    assert_eq!(game.state().root_instance().players[&B].life.get(), 20);
}

fn cast_and_resolve(mut game: MagicEngine, mut id: u64) {
    let card = object_in(&game, Some(A), ZoneKind::Hand, DARKNESS);
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: card },
    );
    let MagicOutcome::SuspendedModes(modes) = outcome else {
        panic!("casting form announcement: {outcome:?}")
    };
    assert_eq!(modes.authority, A);
    both(&game, "casting form decision");
    let command = modes.choose_modes(vec![ModeId(2)]).unwrap();
    id = game.pending_command_id().unwrap().0;
    let outcome = issued(&mut game, &mut id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::Suspended(_)),
        "target announcement: {outcome:?}"
    );
    both(&game, "target decision");
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    let black = object_in(&game, None, ZoneKind::Battlefield, OFFENDER);
    let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    assert!(decision.choose_single(Target::Object(black)).is_none());
    let command = decision.choose_single(Target::Object(target)).unwrap();
    id = game.pending_command_id().unwrap().0;
    let outcome = issued(&mut game, &mut id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}")
    };
    assert_eq!((payment.player, payment.authority), (A, A));
    both(&game, "payment decision");
    // Resume the payment independently. Reconstruct it from
    // that recipient's view and plan a new payment against the restored root.
    let mut payer = root(&game, A).expect("independent payment root");
    let pending = payer.pending_payment().expect("restored payment decision");
    assert_eq!((pending.player, pending.authority), (A, A));
    let payer_id = payer.pending_command_id().expect("restored command id");
    let picks = payment_picks(&payer);
    assert_eq!(pending.sacrifices, picks);
    let altered = crate::knight::root_with_graph(&game, A, |graph| {
        let offer = graph.pending_payment.as_mut().expect("payer's offer");
        assert_eq!(offer.offered_sacrifices.len(), 3);
        offer.offered_sacrifices.truncate(2);
    });
    assert!(matches!(
        altered,
        Err(vizier_magic_wire::SimulationError::InvalidObservation)
    ));
    assert!(matches!(
        issued_payment_with_picks(&mut payer, &pending, payer_id, &picks),
        MagicOutcome::Committed(_)
    ));
    paid(&payer);
    both(&payer, "paid payment-root branch");
    let mut payer_id = payer_id.0 + 1;
    resolve(&mut payer, &mut payer_id);
    resolved(&payer);
    both(&payer, "resolved payment-root branch");

    let command_id = game.pending_command_id().unwrap();
    let picks = payment_picks(&game);
    assert_eq!(payment.sacrifices, picks);
    assert!(matches!(
        issued_payment_with_picks(&mut game, &payment, command_id, &picks),
        MagicOutcome::Committed(_)
    ));
    id = command_id.0 + 1;
    paid(&game);
    both(&game, "paid spell");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("independent paid root");
        paid(&branch);
        let mut branch_id = 5000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        resolved(&branch);
        both(&branch, "resolved branch");
    }
    paid(&game);
    resolve(&mut game, &mut id);
    resolved(&game);
    both(&game, "resolved control");
}

#[test]
fn spinning_darkness_printed_issued_cost_and_recipient_roots() {
    let game = fixture();
    both(&game, "initial");
    // The list is bottom to top: darkness, mythos, bear, assassin, offender.
    let expected = [DARKNESS, MYTHOS, BEAR, ASSASSIN, OFFENDER];
    let flow = game.state().active_flow_context().unwrap();
    let definitions: Vec<_> = region(&game, A, ZoneKind::Graveyard)
        .into_iter()
        .map(|object| {
            flow.objects()
                .find(|(id, _)| *id == object)
                .unwrap()
                .1
                .representation
                .card_like()
                .unwrap()
                .card_definition()
                .unwrap()
        })
        .collect();
    assert_eq!(
        definitions,
        expected.map(|oracle| game.card_pack().id_for_oracle(oracle).unwrap())
    );
    for viewer in [A, B] {
        let branch = root(&game, viewer).expect("independent initial root");
        cast_and_resolve(branch, 1000 + u64::from(viewer.0) * 100);
    }
    cast_and_resolve(game, 2000);
}
