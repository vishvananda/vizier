use super::*;
use crate::game::mana::{ManaSpendKind, ManaSpendPermissions, UnlimitedMana, spend_mana};
use crate::game::{CommandRejection, PaymentSelection};
use crate::state::{ManaRequirement, StackChoices};
use crate::{CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId};

fn setup() -> (MagicEngine, ObjectId, Vec<ObjectId>) {
    setup_with_helper_text("")
}

fn setup_with_helper_text(text: &str) -> (MagicEngine, ObjectId, Vec<ObjectId>) {
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a131","name":"Generic Improvise Spell","layout":"normal","mana_cost":"{2}","type_line":"Creature — Human","oracle_text":"Improvise","keywords":["Improvise"],"power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a132","name":"Generic Artifact","layout":"normal","type_line":"Artifact Creature — Golem","oracle_text":"","power":"1","toughness":"1"}"#,
    );
    let source = source.replace(r#""oracle_text":"""#, &format!(r#""oracle_text":"{text}""#));
    let source = if text.is_empty() {
        source
    } else {
        source
            .replace("Artifact Creature — Golem", "Artifact")
            .replace(r#","power":"1","toughness":"1""#, "")
    };
    let pack = CardPack::from_json_lines(&source).unwrap();
    let spell = pack.id_for_name("Generic Improvise Spell").unwrap();
    let helper = pack.id_for_name("Generic Artifact").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"improvise-pay001"),
        [126; 32],
        pack,
        [
            (PlayerId(1), vec![spell, helper, helper, helper]),
            (PlayerId(2), vec![helper; 4]),
        ],
        4,
    )
    .unwrap();
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let subject = *hand
        .iter()
        .find(|id| engine.card_definition(**id) == Some(spell))
        .unwrap();
    let helpers = hand
        .into_iter()
        .filter(|id| *id != subject)
        .map(|card| {
            crate::game::tests::instance_isolation::move_card(
                &mut engine,
                card,
                ZoneKind::Battlefield,
            )
        })
        .collect();
    (engine, subject, helpers)
}

fn meta(engine: &MagicEngine) -> crate::MagicCommandMeta {
    crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

pub(in crate::game) fn artifact_taps_are_atomic_costs_and_never_spent_mana() {
    let (mut engine, spell, helpers) = setup();
    let subject = InFlightSubject::Cast(spell);
    let requirements = engine
        .requirements_for_subject(subject, &StackChoices::default())
        .unwrap();
    let plan = engine
        .auto_pay_plan_for_subject_with_selected(PlayerId(1), subject, &requirements, &[])
        .unwrap();
    assert_eq!(plan.len(), 2);
    assert!(plan.iter().all(|source| is_improvise(*source)));
    assert!(available(&engine, PlayerId(2), subject).is_empty());
    assert!(
        available(
            &engine,
            PlayerId(1),
            InFlightSubject::ResolutionSpell(spell)
        )
        .is_empty()
    );
    let outcome = engine.submit(meta(&engine), MagicCommand::CastSpell { object: spell });
    let MagicOutcome::SuspendedPayment(prompt) = outcome else {
        panic!("{outcome:?}")
    };
    let selected = available(&engine, PlayerId(1), subject);
    let hash = engine.state.canonical_hash();
    for (sources, reason) in [
        (selected.clone(), CommandRejection::CannotPay),
        (
            vec![selected[0], selected[0]],
            CommandRejection::UnknownPaymentSource,
        ),
    ] {
        let outcome = engine.submit(
            meta(&engine),
            MagicCommand::ChoosePayment {
                decision_id: prompt.id,
                decision_revision: prompt.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sources,
                    ..Default::default()
                }),
            },
        );
        assert_eq!(outcome, MagicOutcome::Rejected(reason));
        assert_eq!(engine.state.canonical_hash(), hash);
    }
    let outcome = engine.submit(
        meta(&engine),
        MagicCommand::ChoosePayment {
            decision_id: prompt.id,
            decision_revision: prompt.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: selected[..2].to_vec(),
                ..Default::default()
            }),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
    for (index, helper) in helpers.iter().enumerate() {
        let ObjectRole::Permanent(permanent) = &engine.state.objects().get(*helper).unwrap().role
        else {
            panic!("helper")
        };
        assert_eq!(permanent.tapped, index < 2);
    }
    let stack = engine.stack_objects();
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack[0]).unwrap().role else {
        panic!("spell")
    };
    assert!(
        spell.payment.payments.is_empty(),
        "improvise spends no mana"
    );
    let replay =
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap();
    assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
}

pub(in crate::game) fn assistance_only_pays_generic_spell_costs_and_cannot_be_retained() {
    let (engine, spell, _) = setup();
    let credit = unit(available(&engine, PlayerId(1), InFlightSubject::Cast(spell))[0]);
    let permissions = ManaSpendPermissions::default();
    for requirement in [
        ManaRequirement::Colorless(1_i64.into()),
        ManaRequirement::Colored(crate::state::Color::Blue, 1_i64.into()),
        ManaRequirement::Snow(1_i64.into()),
        ManaRequirement::Hybrid(
            crate::state::Color::Blue,
            crate::state::Color::White,
            1_i64.into(),
        ),
    ] {
        assert!(
            spend_mana(
                std::slice::from_ref(&credit),
                &[requirement],
                &ManaSpendKind::Spell(Vec::new().into()),
                &permissions,
                UnlimitedMana::default()
            )
            .is_none()
        );
    }
    assert!(
        spend_mana(
            std::slice::from_ref(&credit),
            &[ManaRequirement::Generic(1_i64.into())],
            &ManaSpendKind::ActivatedAbility(Vec::new().into()),
            &permissions,
            UnlimitedMana::default()
        )
        .is_none()
    );
    let mut payment = spend_mana(
        &[credit],
        &[ManaRequirement::Generic(1_i64.into())],
        &ManaSpendKind::Spell(Vec::new().into()),
        &permissions,
        UnlimitedMana::default(),
    )
    .unwrap();
    assert!(finalize_payment(&mut payment));
    assert!(payment.record.payments.is_empty());
    assert!(payment.remaining.is_empty());
}

pub(in crate::game) fn improvise_taps_follow_mana_abilities_even_for_reversed_manual_selection() {
    let (engine, spell, helpers) = setup_with_helper_text("{T}: Add {C}.");
    let subject = InFlightSubject::Cast(spell);
    let improvise = available(&engine, PlayerId(1), subject)[0];
    let mana = ManaAbilityActivation {
        source: helpers[1],
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    let mut pool = Vec::new();
    let plan = engine
        .source_activation_plan_for_subject(
            PlayerId(1),
            subject,
            &[improvise, mana],
            &[],
            None,
            &mut pool,
        )
        .unwrap();
    let taps = plan
        .mutations
        .iter()
        .filter_map(|event| match event {
            crate::state::MagicEventKind::PermanentChanged { object, after, .. }
                if after.tapped =>
            {
                Some(*object)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(taps, [helpers[1], helpers[0]]);
    assert_eq!(
        plan.mana_activations.len(),
        1,
        "improvise never activates a mana ability"
    );
}

pub(in crate::game) fn assert_improvise_payment_contract() {
    artifact_taps_are_atomic_costs_and_never_spent_mana();
    assistance_only_pays_generic_spell_costs_and_cannot_be_retained();
    improvise_taps_follow_mana_abilities_even_for_reversed_manual_selection();
}
