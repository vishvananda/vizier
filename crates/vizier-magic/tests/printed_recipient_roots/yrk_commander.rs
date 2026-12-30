//! Commander ninjutsu from Yuriko's actual command zone.
use crate::common::{finish_payment, issued, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    ObjectRole, PhaseKind, PriorityState, StepKind, TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const YURIKO: &str = "a7043fbd-1dfd-42cf-be4b-cc343d0949e5";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const SOURCE: &str = r#"{"id":"fe9be3e0-076c-4703-9750-2a6b0a178bc9","oracle_id":"a7043fbd-1dfd-42cf-be4b-cc343d0949e5","name":"Yuriko, the Tiger's Shadow","original_set_codes":[],"layout":"normal","mana_cost":"{1}{U}{B}","type_line":"Legendary Creature — Human Ninja","oracle_text":"Commander ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand or the command zone tapped and attacking.)\nWhenever a Ninja you control deals combat damage to a player, reveal the top card of your library and put that card into your hand. Each opponent loses life equal to that card's mana value.","power":"1","toughness":"3","loyalty":null,"defense":null,"keywords":["Commander ninjutsu"],"produced_mana":null,"colors":["B","U"],"color_identity":["B","U"],"color_indicator":null,"games":["paper","mtgo"],"set":"cmm","collector_number":"364","scryfall_uri":"https://scryfall.com/card/cmm/364/yuriko-the-tigers-shadow?utm_source=api","all_parts":[],"card_faces":[]}"#;

fn source_line<'a>(source: &'a str, oracle: &str) -> &'a str {
    source
        .lines()
        .find(|line| line.contains(oracle))
        .expect("printed source")
}

fn fixture() -> (MagicEngine, u64) {
    let sources = [
        SOURCE,
        source_line(include_str!("carnage_sources.jsonl"), MEMNITE),
        source_line(include_str!("beetle-sources.jsonl"), ISLAND),
        source_line(include_str!("nightshade_assassin_sources.jsonl"), SWAMP),
    ]
    .join("\n");
    let pack = wire_pack(&sources);
    let card = |oracle| pack.id_for_oracle(oracle).unwrap();
    // Seven of nine cards always include all three definitions.
    let deck_a = [ISLAND, SWAMP, MEMNITE]
        .into_iter()
        .flat_map(|name| std::iter::repeat_n(card(name), 3))
        .collect();
    let deck_b = vec![card(ISLAND); 9];
    let commander = card(YURIKO);
    let topology = TopologyDescriptor::standard_two_player([A, B], 20_i64.into());
    let mut game = MagicEngine::new_with_fixture_commanders(
        MatchId([206; 16]),
        [206; 32],
        pack,
        &topology,
        vec![(A, deck_a), (B, deck_b)],
        &[],
        &[(A, commander)],
    )
    .unwrap();
    let mut id = 1;
    for player in [A, B] {
        assert!(matches!(
            issued(&mut game, &mut id, player, &MagicCommand::KeepOpeningHand),
            MagicOutcome::Committed(_)
        ));
    }
    for _ in 0..10 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let land = object_in(&game, Some(A), ZoneKind::Hand, ISLAND);
    assert!(matches!(
        issued(
            &mut game,
            &mut id,
            A,
            &MagicCommand::PlayLand { object: land }
        ),
        MagicOutcome::Committed(_)
    ));
    let attacker = object_in(&game, Some(A), ZoneKind::Hand, MEMNITE);
    let result = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: attacker },
    );
    finish_payment(&mut game, &mut id, result);
    resolve(&mut game, &mut id);
    // Decline the first attack and play a land on B's turn, keeping B at
    // seven cards after the draw and avoiding a cleanup discard decision.
    let mut b_played_land = false;
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.ordinal >= 3
            && flow.flow().turn.phase == PhaseKind::PrecombatMain
            && flow.flow().turn.step.is_none()
        {
            break;
        }
        if flow.flow().turn.normal_turn_player == B
            && flow.flow().turn.phase == PhaseKind::PrecombatMain
            && flow.flow().turn.step.is_none()
            && !b_played_land
        {
            let land = object_in(&game, Some(B), ZoneKind::Hand, ISLAND);
            assert!(matches!(
                issued(
                    &mut game,
                    &mut id,
                    B,
                    &MagicCommand::PlayLand { object: land }
                ),
                MagicOutcome::Committed(_)
            ));
            b_played_land = true;
        } else if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let active = flow.flow().turn.normal_turn_player;
            let defender = if active == A { B } else { A };
            assert!(matches!(
                issued(
                    &mut game,
                    &mut id,
                    active,
                    &MagicCommand::DeclareAttackers {
                        attackers: vec![],
                        defender,
                        bands: vec![],
                        attacker_defenders: vec![]
                    }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(
                pass(&mut game, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
    }
    assert!(b_played_land, "B played a land before A's next turn");
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.normal_turn_player, A);
    assert!(flow.flow().turn.ordinal >= 3);
    assert_eq!(flow.flow().turn.phase, PhaseKind::PrecombatMain);
    assert!(flow.flow().turn.step.is_none());
    let land = object_in(&game, Some(A), ZoneKind::Hand, SWAMP);
    assert!(matches!(
        issued(
            &mut game,
            &mut id,
            A,
            &MagicCommand::PlayLand { object: land }
        ),
        MagicOutcome::Committed(_)
    ));
    (game, id)
}

fn unblocked(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..10 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    let attacker = object_in(game, None, ZoneKind::Battlefield, MEMNITE);
    assert!(matches!(
        issued(
            game,
            id,
            A,
            &MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![]
            }
        ),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..10 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert!(matches!(
        issued(
            game,
            id,
            B,
            &MagicCommand::DeclareBlockers { blocks: vec![] }
        ),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn printed_yuriko_command_ninjutsu_from_serialized_roots() {
    let (mut native, mut id) = fixture();
    unblocked(&mut native, &mut id);
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "Yuriko", "unblocked attacker");
        let mut game = root(&native, viewer).expect("unblocked independent root");
        let mut next = 5000;
        tap_mana(&mut game, &mut next, A, ISLAND, 1);
        tap_mana(&mut game, &mut next, A, SWAMP, 1);
        let attacker = object_in(&game, None, ZoneKind::Battlefield, MEMNITE);
        let source = object_in(&game, None, ZoneKind::Command, YURIKO);
        let activation = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        };
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut game, &mut next, A, &activation)
        else {
            panic!("ninjutsu payment")
        };
        assert!(payment.sacrifices.contains(&attacker));
        for recipient in [A, B] {
            view_roundtrip_and_root(&game, recipient, "Yuriko", "return payment");
        }
        let mut payer = root(&game, A).expect("payer's independent root");
        let payment = payer.pending_payment().unwrap();
        let attacker = object_in(&payer, None, ZoneKind::Battlefield, MEMNITE);
        let mut payment_id = payer.pending_command_id().unwrap().0;
        let command = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0, 1],
                sacrifices: vec![attacker],
                ..Default::default()
            }),
        };
        assert!(matches!(
            issued(&mut payer, &mut payment_id, A, &command),
            MagicOutcome::Committed(_)
        ));
        object_in(&payer, Some(A), ZoneKind::Hand, MEMNITE);
        object_in(&payer, None, ZoneKind::Command, YURIKO);
        for recipient in [A, B] {
            view_roundtrip_and_root(&payer, recipient, "Yuriko", "ability on stack");
        }
        resolve(&mut payer, &mut payment_id);
        let yuriko = object_in(&payer, None, ZoneKind::Battlefield, YURIKO);
        let flow = payer.state().active_flow_context().unwrap();
        let object = flow.objects().find(|(id, _)| *id == yuriko).unwrap().1;
        assert!(matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped));
        assert!(
            flow.flow()
                .combat
                .as_ref()
                .unwrap()
                .attackers
                .iter()
                .any(|attack| attack.attacker == yuriko && attack.defending_player == B)
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(&payer, recipient, "Yuriko", "tapped and attacking");
        }
    }
}
