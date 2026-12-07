use super::*;
use vizier_magic::{ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a151","name":"Generic Contribution Creature","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature","oracle_text":"Assist","keywords":[],"power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-00000000a152","name":"Generic Green Mana Source","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {G}."}
{"oracle_id":"00000000-0000-4000-8000-00000000a153","name":"Generic Blue Mana Source","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {U}."}"#;

fn fixture() -> (MagicEngine, CardPack, ObjectId) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let spell = pack.id_for_name("Generic Contribution Creature").unwrap();
    let green = pack.id_for_name("Generic Green Mana Source").unwrap();
    let blue = pack.id_for_name("Generic Blue Mana Source").unwrap();
    let cards = [
        (spell, PlayerId(1), ZoneKind::Hand),
        (green, PlayerId(1), ZoneKind::Battlefield),
        (blue, PlayerId(2), ZoneKind::Battlefield),
        (blue, PlayerId(2), ZoneKind::Battlefield),
    ]
    .into_iter()
    .map(|(definition, owner, zone)| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([6; 16]),
        [128; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let spell = object(&engine, spell, ZoneKind::Hand);
    (engine, pack, spell)
}
fn payment_command(engine: &MagicEngine, choice: ManaPaymentChoice) -> MagicCommand {
    let payment = engine.pending_payment().unwrap();
    MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice,
    }
}
fn answer(engine: &mut MagicEngine, pack: &CardPack, choice: ManaPaymentChoice) -> MagicOutcome {
    let player = engine.pending_payment().unwrap().player;
    let command = payment_command(engine, choice);
    stage_continuation_tests::answer_after_restore(engine, pack.clone(), player, command).0
}
pub(super) fn assist_checkpoint_preserves_both_payers_and_resumes_exact_payment() {
    let (mut engine, pack, spell) = fixture();
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(1), 1),
        MagicCommand::CastSpell { object: spell },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    assert_eq!(
        engine.project(PlayerId(1)).payment.unwrap().assist_players,
        vec![PlayerId(2)]
    );
    assert!(matches!(
        answer(
            &mut engine,
            &pack,
            ManaPaymentChoice::Assist {
                player: PlayerId(2)
            }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert!(engine.project(PlayerId(1)).payment.is_none());
    assert_eq!(
        engine.project(PlayerId(2)).payment.unwrap().assist_maximum,
        Some(2)
    );
    let sources = engine.pending_payment().unwrap().sources;
    let mut staged = engine.clone();
    assert!(matches!(
        answer(
            &mut staged,
            &pack,
            ManaPaymentChoice::Pay(PaymentSelection {
                sources: sources.clone(),
                ..Default::default()
            }),
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let caster_prompt = staged.pending_payment().unwrap();
    assert_eq!(caster_prompt.player, PlayerId(1));
    assert!(caster_prompt.cancelable);
    assert!(matches!(
        answer(
            &mut staged,
            &pack,
            ManaPaymentChoice::Pay(PaymentSelection {
                sources: caster_prompt.sources,
                ..Default::default()
            }),
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let contribution = staged.pending_payment().unwrap();
    assert_eq!(contribution.player, PlayerId(2));
    assert!(!contribution.cancelable);
    assert!(contribution.sources.is_empty());
    assert!(matches!(
        answer(
            &mut staged,
            &pack,
            ManaPaymentChoice::Contribute {
                amount: 2,
                payment: PaymentSelection::default()
            },
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert!(matches!(
        answer(
            &mut staged,
            &pack,
            ManaPaymentChoice::Pay(PaymentSelection::default())
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        answer(
            &mut engine,
            &pack,
            ManaPaymentChoice::Contribute {
                amount: 2,
                payment: PaymentSelection {
                    sources,
                    ..Default::default()
                }
            }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert!(engine.project(PlayerId(2)).payment.is_none());
    assert!(
        engine
            .project(PlayerId(1))
            .payment
            .unwrap()
            .assist_players
            .is_empty()
    );
    assert!(matches!(
        answer(&mut engine, &pack, ManaPaymentChoice::auto_pay()),
        MagicOutcome::Committed(_)
    ));
}
pub(super) fn assist_wire_choice_roundtrip_and_old_checkpoint_refusal() {
    let (engine, _, _) = fixture();
    for choice in [
        ManaPaymentChoice::Assist {
            player: PlayerId(2),
        },
        ManaPaymentChoice::Contribute {
            amount: 0,
            payment: PaymentSelection::default(),
        },
    ] {
        let command = MagicCommand::ChoosePayment {
            decision_id: DecisionId(42),
            decision_revision: StateRevision(24),
            choice,
        };
        assert_eq!(
            decode_stored_command(encode_stored_command(&command)).unwrap(),
            command
        );
    }
    let bytes = encode_checkpoint_bytes(&engine);
    let mut old = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    old.state
        .as_mut()
        .unwrap()
        .header
        .as_mut()
        .unwrap()
        .state_codec_version -= 1;
    assert!(decode_checkpoint_bytes(&old.encode_to_vec(), fixture().1).is_err());
}
