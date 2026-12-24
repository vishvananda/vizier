use super::*;
use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
use crate::game::{CommandRejection, PaymentSelection};
use crate::{CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{ActorId, ClientCommandId};

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> crate::MagicCommandMeta {
    crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
use crate::state::{MagicEventKind, ManaRequirement, RulesSource, StackChoices};
use vizier_core::MatchId;

fn setup() -> (MagicEngine, ObjectId, Vec<ObjectId>) {
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d661","name":"Generic Delve Spell","layout":"normal","mana_cost":"{2}","type_line":"Creature — Fish","oracle_text":"Delve","keywords":["Delve"],"power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d662","name":"Generic Graveyard Card","layout":"normal","type_line":"Creature — Human","oracle_text":"","power":"1","toughness":"1"}"#,
    );
    let pack = CardPack::from_json_lines(source).expect("delve pack");
    let spell = pack.id_for_name("Generic Delve Spell").expect("spell");
    let fodder = pack.id_for_name("Generic Graveyard Card").expect("fodder");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"delve-payment001"),
        [66; 32],
        pack,
        [
            (PlayerId(1), vec![spell, fodder, fodder, fodder]),
            (PlayerId(2), vec![fodder; 4]),
        ],
        4,
    )
    .expect("engine");
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let subject = *hand
        .iter()
        .find(|id| engine.card_definition(**id) == Some(spell))
        .expect("subject");
    let mut cards = Vec::new();
    for card in hand.into_iter().filter(|id| *id != subject) {
        cards.push(crate::game::tests::instance_isolation::move_card(
            &mut engine,
            card,
            ZoneKind::Graveyard,
        ));
    }
    (engine, subject, cards)
}

pub(in crate::game) fn assert_delve_generic_payment_and_atomic_exile() {
    let (mut engine, spell, cards) = setup();
    let subject = InFlightSubject::Cast(spell);
    let choices = StackChoices::default();
    let requirements = engine
        .requirements_for_subject(subject, &choices)
        .expect("cost");
    let plan = engine
        .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, &[])
        .expect("delve plan");
    assert_eq!(plan.len(), 2);
    assert!(plan.iter().all(|source| is_delve(*source)));
    assert!(available(&engine, PlayerId(2), subject).is_empty());
    assert!(
        available(
            &engine,
            PlayerId(1),
            InFlightSubject::ResolutionSpell(spell)
        )
        .is_empty()
    );
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::CastSpell { object: spell },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}")
    };
    let selected = available(&engine, PlayerId(1), subject);
    let excessive = PaymentSelection {
        sources: selected.clone(),
        ..PaymentSelection::default()
    };
    let refused = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(excessive),
        },
    );
    assert_eq!(refused, MagicOutcome::Rejected(CommandRejection::CannotPay));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        3
    );
    let payment = engine.pending_payment().expect("prompt retained");
    let selection = PaymentSelection {
        sources: selected[..2].to_vec(),
        ..PaymentSelection::default()
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(selection),
        },
    ));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert!(engine.player(PlayerId(1)).expect("player").mana.is_empty());
    let exits: Vec<_> = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch)
                if batch
                    .transitions
                    .iter()
                    .any(|transition| cards.contains(&transition.old_object)) =>
            {
                Some(batch)
            }
            _ => None,
        })
        .collect();
    assert_eq!(exits.len(), 1, "delve exiles share one cost event");
    assert!(exits[0].simultaneous);
    assert_eq!(exits[0].transitions.len(), 2);
    let replay = MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
        .expect("delve payment replays");
    assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());

    let stack = engine.stack_objects();
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack[0]).expect("spell").role
    else {
        panic!("spell role")
    };
    assert_eq!(spell.payment.payments.len(), 2);
    assert!(spell.payment.payments.iter().all(|entry| matches!(
        entry.source,
        RulesSource::Object(ObjectReference::LastKnown(_))
    )));
    assert!(
        cards
            .iter()
            .take(2)
            .all(|id| engine.state.objects().get(*id).is_none())
    );
}

pub(in crate::game) fn assert_delve_cannot_pay_nongeneric_or_abilities() {
    let (engine, spell, cards) = setup();
    let credit = unit(available(&engine, PlayerId(1), InFlightSubject::Cast(spell))[0]);
    let permits = ManaSpendPermissions::default();
    for requirement in [
        ManaRequirement::Colorless(1_i64.into()),
        ManaRequirement::Colored(crate::state::Color::Black, 1_i64.into()),
        ManaRequirement::Snow(1_i64.into()),
    ] {
        assert!(
            spend_mana(
                std::slice::from_ref(&credit),
                &[requirement],
                &ManaSpendKind::Spell(Vec::new().into()),
                &permits,
                UnlimitedMana::default()
            )
            .is_none()
        );
    }
    assert!(
        spend_mana(
            &[credit],
            &[ManaRequirement::Generic(1_i64.into())],
            &ManaSpendKind::ActivatedAbility(Vec::new().into()),
            &permits,
            UnlimitedMana::default()
        )
        .is_none()
    );
    let activation = ManaAbilityActivation {
        source: cards[0],
        ability_ordinal: DELVE_ORDINAL,
        mana_kind: Some(ManaKind::Black.into()),
        sacrifice: None,
        counters_removed: None,
    };
    assert!(!available(&engine, PlayerId(1), InFlightSubject::Cast(spell)).contains(&activation));
}

#[test]
fn delve_records_the_graveyard_incarnation_of_a_mana_sacrifice() {
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d663","name":"Generic Delve Spell","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Fish","oracle_text":"Delve","keywords":["Delve"],"power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d664","name":"Generic Mana Sacrifice","layout":"normal","type_line":"Artifact","oracle_text":"Sacrifice this artifact: Add {B}."}"#,
    );
    let pack = CardPack::from_json_lines(source).expect("delve pack");
    let spell = pack.id_for_name("Generic Delve Spell").expect("spell");
    let artifact = pack
        .id_for_name("Generic Mana Sacrifice")
        .expect("mana source");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"delve-payment002"),
        [66; 32],
        pack,
        [
            (player, vec![spell, artifact]),
            (PlayerId(2), vec![artifact; 2]),
        ],
        2,
    )
    .expect("engine");
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)));
    let subject = *hand
        .iter()
        .find(|id| engine.card_definition(**id) == Some(spell))
        .unwrap();
    let card = *hand
        .iter()
        .find(|id| engine.card_definition(**id) == Some(artifact))
        .unwrap();
    let permanent =
        crate::game::tests::instance_isolation::move_card(&mut engine, card, ZoneKind::Battlefield);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, player, 1),
        MagicCommand::CastSpell { object: subject },
    ) else {
        panic!("the mana sacrifice can fund the announcement");
    };
    let activation = *payment
        .sources
        .iter()
        .find(|source| source.source == permanent)
        .unwrap();
    let pay = |engine: &mut MagicEngine, sources| {
        engine.submit(
            meta(engine, player, 1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sources,
                    ..Default::default()
                }),
            },
        )
    };
    let before = engine.state.canonical_hash();
    assert_eq!(
        pay(&mut engine, vec![exile(permanent), activation]),
        MagicOutcome::Rejected(CommandRejection::UnknownPaymentSource)
    );
    assert_eq!(engine.state.canonical_hash(), before);
    committed(&pay(&mut engine, vec![activation, exile(permanent)]));

    let stack = engine.stack_objects();
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack[0]).unwrap().role else {
        panic!("stack spell");
    };
    assert_eq!(spell.payment.payments.len(), 2);
    let captured = |kind| {
        let entry = spell
            .payment
            .payments
            .iter()
            .find(|entry| entry.kind == kind)
            .unwrap();
        let RulesSource::Object(ObjectReference::LastKnown(id)) = entry.source else {
            panic!("departed source snapshot");
        };
        &engine.state.last_known.get(id).unwrap().object
    };
    assert_eq!(captured(ManaKind::Black).id, permanent);
    let delved = captured(ManaKind::Colorless);
    assert_ne!(delved.id, permanent);
    assert_eq!(
        delved.location,
        engine.location(ZoneKind::Graveyard, Some(player))
    );
    assert!(engine.player(player).unwrap().mana.is_empty());
    let replay = MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
        .expect("delve after mana replays");
    assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
}
