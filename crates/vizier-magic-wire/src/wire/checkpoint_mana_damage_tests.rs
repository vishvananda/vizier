use super::*;
use crate::state::ManaKind;
use crate::{ManaAbilityActivation, ManaPaymentChoice};

const A: PlayerId = PlayerId(1);
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000097011","name":"Pain Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {G} or {W}. This land deals 1 damage to you."}
{"oracle_id":"00000000-0000-4000-8000-000000097012","name":"Small Shield","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Prevent the next 1 damage that would be dealt to any target this turn."}
{"oracle_id":"00000000-0000-4000-8000-000000097013","name":"Large Shield","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Prevent the next 2 damage that would be dealt to any target this turn."}
{"oracle_id":"00000000-0000-4000-8000-000000097014","name":"Green Creature","layout":"normal","type_line":"Creature","mana_cost":"{G}","power":"1","toughness":"1","oracle_text":""}"#;

fn ready() -> (MagicEngine, CardPack, u64) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let deck = [
        "Pain Land",
        "Small Shield",
        "Large Shield",
        "Green Creature",
    ]
    .map(|name| pack.id_for_name(name).unwrap())
    .to_vec();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [37; 32],
        pack.clone(),
        [(A, deck.clone()), (PlayerId(2), deck)],
        4,
    )
    .unwrap();
    let land = object(
        &engine,
        pack.id_for_name("Pain Land").unwrap(),
        ZoneKind::Hand,
    );
    let mut next = 1;
    commit_test_command(
        &mut engine,
        &mut next,
        A,
        MagicCommand::PlayLand { object: land },
    );
    for name in ["Small Shield", "Large Shield"] {
        let card = object(&engine, pack.id_for_name(name).unwrap(), ZoneKind::Hand);
        let outcome = engine.submit(
            meta(&engine, next),
            MagicCommand::CastSpell { object: card },
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("shield targets: {outcome:?}")
        };
        let mut outcome = engine.submit(
            meta(&engine, next),
            targets.choose_single(Target::Player(A)).unwrap(),
        );
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            outcome = engine.submit(
                meta(&engine, next),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
                },
            );
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        next += 1;
        for _ in 0..2 {
            let player = engine.project(A).priority.holder.unwrap();
            commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
        }
    }
    (engine, pack, next)
}

#[test]
fn mana_damage_checkpoint_resumes_direct_and_automatic_payments() {
    for payment in [false, true] {
        let (mut engine, pack, command) = ready();
        let land = object(
            &engine,
            pack.id_for_name("Pain Land").unwrap(),
            ZoneKind::Battlefield,
        );
        let outcome = if payment {
            let card = object(
                &engine,
                pack.id_for_name("Green Creature").unwrap(),
                ZoneKind::Hand,
            );
            let outcome = engine.submit(
                meta(&engine, command),
                MagicCommand::CastSpell { object: card },
            );
            let MagicOutcome::SuspendedPayment(pending) = outcome else {
                panic!("payment: {outcome:?}")
            };
            engine.submit(
                meta(&engine, command),
                MagicCommand::ChoosePayment {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            )
        } else {
            engine.submit(
                meta(&engine, command),
                MagicCommand::ActivateManaAbility {
                    activation: ManaAbilityActivation {
                        source: land,
                        ability_ordinal: 1,
                        mana_kind: Some(ManaKind::Green.into()),
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            )
        };
        let MagicOutcome::SuspendedDamageOrder(pending) = outcome else {
            panic!("mana damage order: {outcome:?}")
        };
        let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
            .expect("mana damage checkpoint");
        let answer = pending.choose(pending.options[0].id).unwrap();
        let metadata = meta(&engine, command);
        let outcome = engine.submit(metadata, answer.clone());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(restored.submit(metadata, answer.clone()), outcome);
        assert_eq!(restored.submit(metadata, answer), outcome);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert_eq!(engine.state().root_instance().players[&A].life.get(), 20);
        assert!(engine.serialization_record().in_flight.is_none());
        assert_eq!(engine.project(A).stack.len(), usize::from(payment));
    }
}
