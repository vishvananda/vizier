use super::*;
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, MagicCommand, MagicCommandMeta};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId};

fn setup(cost: &str, text: &str) -> (MagicEngine, ObjectId) {
    setup_with_sacrificed_sources(cost, text, false)
}

fn setup_with_sacrificed_sources(
    cost: &str,
    text: &str,
    sacrificed: bool,
) -> (MagicEngine, ObjectId) {
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000a141", "name":"Generic Assisted Spell", "layout":"normal",
        "mana_cost":cost, "type_line":"Creature — Human", "oracle_text":text,
        "keywords":[], "power":"2", "toughness":"2"
    });
    let sources = format!(
        "{source}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a142","name":"Generic Green Source","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {G}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a143","name":"Generic Blue Source","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {U}."}"#
    );
    let sources = if sacrificed {
        sources
            .replace("{T}: Add {G}.", "{T}, Sacrifice this land: Add {G}{G}.")
            .replace("{T}: Add {U}.", "{T}, Sacrifice this land: Add {U}{U}.")
    } else {
        sources
    };
    let pack = CardPack::from_json_lines(&sources).unwrap();
    let spell = pack.id_for_name("Generic Assisted Spell").unwrap();
    let green = pack.id_for_name("Generic Green Source").unwrap();
    let blue = pack.id_for_name("Generic Blue Source").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"assist-pay-test1"),
        [127; 32],
        pack,
        [
            (PlayerId(1), vec![spell, green, green, green]),
            (PlayerId(2), vec![blue; 4]),
        ],
        4,
    )
    .unwrap();
    let mut subject = None;
    for player in [PlayerId(1), PlayerId(2)] {
        let hand = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .to_vec();
        for object in hand {
            if engine.card_definition(object) == Some(spell) {
                subject = Some(object);
            } else {
                crate::game::tests::instance_isolation::move_card(
                    &mut engine,
                    object,
                    ZoneKind::Battlefield,
                );
            }
        }
    }
    (engine, subject.unwrap())
}
fn meta(engine: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}
fn start(engine: &mut MagicEngine, spell: ObjectId) {
    let outcome = engine.submit(
        meta(engine, PlayerId(1)),
        MagicCommand::CastSpell { object: spell },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
}
fn pay(engine: &mut MagicEngine, choice: ManaPaymentChoice) -> MagicOutcome {
    let prompt = engine.pending_payment().unwrap();
    engine.submit(
        meta(engine, prompt.player),
        MagicCommand::ChoosePayment {
            decision_id: prompt.id,
            decision_revision: prompt.expected_revision,
            choice,
        },
    )
}
pub(in crate::game) fn assistant_sources_pay_only_generic_and_commit_before_caster_sources() {
    vizier_engine_testkit::payment_contribution::check_exact_contribution();
    let (mut engine, spell) = setup("{2}{G}", "Assist");
    start(&mut engine, spell);
    assert_eq!(available(&engine), vec![PlayerId(2)]);
    assert!(matches!(
        pay(
            &mut engine,
            ManaPaymentChoice::Assist {
                player: PlayerId(2)
            }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let candidates = contributions(&engine);
    assert_eq!(
        candidates.iter().map(|c| c.amount).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    for candidate in candidates {
        let mut fork = engine.clone();
        let before = fork.state.canonical_hash();
        assert!(matches!(
            pay(
                &mut fork,
                ManaPaymentChoice::Contribute {
                    amount: candidate.amount,
                    payment: candidate.payment
                }
            ),
            MagicOutcome::SuspendedPayment(_)
        ));
        assert_eq!(
            fork.state.canonical_hash(),
            before,
            "bot contributions only announce the exact payment"
        );
    }
    assert_eq!(engine.pending_payment().unwrap().player, PlayerId(2));
    assert_eq!(
        engine.pending_payment_requirements().unwrap().0,
        vec![ManaRequirement::Generic(2.into())]
    );
    let sources = engine.available_mana_abilities(PlayerId(2));
    let hash = engine.state.canonical_hash();
    assert!(matches!(
        pay(
            &mut engine,
            ManaPaymentChoice::Contribute {
                amount: 2,
                payment: PaymentSelection {
                    sources: sources[..2].to_vec(),
                    ..Default::default()
                }
            }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(
        engine.state.canonical_hash(),
        hash,
        "announcements have not committed resources"
    );
    assert_eq!(engine.pending_payment().unwrap().player, PlayerId(1));
    assert_eq!(
        engine.pending_payment_requirements().unwrap().0,
        vec![
            ManaRequirement::Generic(0.into()),
            ManaRequirement::Colored(crate::state::Color::Green, 1.into())
        ]
    );
    let outcome = pay(&mut engine, ManaPaymentChoice::auto_pay());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let object = engine.stack_objects()[0];
    let ObjectRole::Spell(state) = &engine.state.objects().get(object).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(
        state
            .payment
            .payments
            .iter()
            .map(|p| p.amount.get())
            .sum::<i64>(),
        3
    );
    assert_eq!(
        state
            .cost
            .components
            .iter()
            .filter_map(
                |c| if let crate::state::CostComponentKind::Mana(q) = c.kind {
                    Some(super::super::super::payment_requirement::requirement_amount(q).get())
                } else {
                    None
                }
            )
            .sum::<i64>(),
        3
    );
    for (component, amount) in [(0, 2), (1, 1)] {
        assert_eq!(
            state
                .payment
                .payments
                .iter()
                .filter(|p| p.requirement.0 == component)
                .map(|p| p.amount.get())
                .sum::<i64>(),
            amount
        );
    }
    assert!(engine.player(PlayerId(1)).unwrap().mana.is_empty());
    assert!(engine.player(PlayerId(2)).unwrap().mana.is_empty());
    let replay =
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap();
    assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
}
pub(in crate::game) fn illegal_contributions_leave_the_handoff_unchanged() {
    let (mut engine, spell) = setup("{2}{G}", "Assist");
    start(&mut engine, spell);
    let before = engine.in_flight.clone();
    assert!(
        pay(
            &mut engine,
            ManaPaymentChoice::Assist {
                player: PlayerId(1)
            }
        )
        .refused()
    );
    assert_eq!(engine.in_flight, before);
    assert!(
        !pay(
            &mut engine,
            ManaPaymentChoice::Assist {
                player: PlayerId(2)
            }
        )
        .refused()
    );
    let before = engine.in_flight.clone();
    for (amount, sources) in [
        (
            3,
            engine.available_mana_abilities(PlayerId(2))[..3].to_vec(),
        ),
        (
            1,
            engine.available_mana_abilities(PlayerId(1))[..1].to_vec(),
        ),
        (2, vec![engine.available_mana_abilities(PlayerId(2))[0]; 2]),
    ] {
        assert!(
            pay(
                &mut engine,
                ManaPaymentChoice::Contribute {
                    amount,
                    payment: PaymentSelection {
                        sources,
                        ..Default::default()
                    }
                }
            )
            .refused()
        );
        assert_eq!(engine.in_flight, before);
    }
    assert!(matches!(
        pay(&mut engine, ManaPaymentChoice::Cancel),
        MagicOutcome::Rejected(CommandRejection::IllegalPaymentDecision)
    ));
    assert_eq!(engine.in_flight, before);
    assert!(
        !pay(
            &mut engine,
            ManaPaymentChoice::Contribute {
                amount: 0,
                payment: PaymentSelection::default(),
            },
        )
        .refused()
    );
    assert_eq!(engine.pending_payment().unwrap().player, PlayerId(1));
    assert!(matches!(
        pay(&mut engine, ManaPaymentChoice::auto_pay()),
        MagicOutcome::Committed(_)
    ));
}
pub(in crate::game) fn assist_is_unavailable_without_the_keyword_or_a_generic_component() {
    for (cost, text) in [("{2}{G}", ""), ("{G}", "Assist")] {
        let (mut engine, spell) = setup(cost, text);
        start(&mut engine, spell);
        assert!(available(&engine).is_empty());
        assert!(
            pay(
                &mut engine,
                ManaPaymentChoice::Assist {
                    player: PlayerId(2)
                }
            )
            .refused()
        );
    }
}

pub(in crate::game) fn sacrificed_sources_keep_each_payers_snapshot_provenance() {
    use crate::state::{ObjectReference, RulesSource};
    let (mut engine, spell) = setup_with_sacrificed_sources("{2}{G}", "Assist", true);
    start(&mut engine, spell);
    let green = engine.available_mana_abilities(PlayerId(1))[0];
    assert!(
        !pay(
            &mut engine,
            ManaPaymentChoice::Assist {
                player: PlayerId(2)
            }
        )
        .refused()
    );
    let blue = engine.available_mana_abilities(PlayerId(2))[0];
    assert!(
        !pay(
            &mut engine,
            ManaPaymentChoice::Contribute {
                amount: 2,
                payment: PaymentSelection {
                    sources: vec![blue],
                    ..Default::default()
                }
            }
        )
        .refused()
    );
    let result = pay(
        &mut engine,
        ManaPaymentChoice::Pay(PaymentSelection {
            sources: vec![green],
            ..Default::default()
        }),
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    let ObjectRole::Spell(spell) = &engine
        .state
        .objects()
        .get(engine.stack_objects()[0])
        .unwrap()
        .role
    else {
        panic!("spell");
    };
    for payment in &spell.payment.payments {
        let RulesSource::Object(ObjectReference::LastKnown(id)) = payment.source else {
            panic!("sacrificed source snapshot");
        };
        let expected = if payment.kind == crate::state::ManaKind::Green {
            green.source
        } else {
            blue.source
        };
        assert_eq!(
            engine.state.last_known.get(id).unwrap().object.id,
            expected,
            "payment source is the actual payer's sacrificed permanent"
        );
    }
    let pool = &engine.player(PlayerId(1)).unwrap().mana;
    assert_eq!(pool.len(), 1);
    assert_eq!(pool[0].amount.get(), 1);
    let ObjectReference::LastKnown(id) = pool[0].source else {
        panic!("remaining mana snapshot");
    };
    assert_eq!(
        engine.state.last_known.get(id).unwrap().object.id,
        green.source
    );
    let replay =
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap();
    assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
}

#[test]
fn assist_mana_windows_change_payer_before_locking_a_contribution() {
    let caster = PlayerId(1);
    let assistant = PlayerId(2);
    let (mut engine, spell) = setup("{2}{G}", "Assist");
    start(&mut engine, spell);
    let original = engine.state.canonical_hash();
    let helper_source = engine.available_mana_abilities(assistant)[0];
    let caster_sources = engine.available_mana_abilities(caster)[..2].to_vec();
    assert!(matches!(
        pay(&mut engine, ManaPaymentChoice::Assist { player: assistant }),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(current_stage(&engine), Some(AssistManaStage::AssistantMana));
    assert_eq!(engine.pending_payment().unwrap().player, assistant);
    assert!(!engine.pending_payment().unwrap().cancelable);
    assert!(matches!(
        pay(&mut engine, ManaPaymentChoice::Cancel),
        MagicOutcome::Rejected(CommandRejection::IllegalPaymentDecision)
    ));
    assert!(matches!(
        pay(
            &mut engine,
            ManaPaymentChoice::Pay(PaymentSelection {
                sources: vec![helper_source],
                ..Default::default()
            })
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(current_stage(&engine), Some(AssistManaStage::CasterMana));
    let caster_prompt = engine.pending_payment().unwrap();
    assert_eq!(caster_prompt.player, caster);
    assert!(caster_prompt.cancelable);
    let mut abandoned = engine.clone();
    assert!(matches!(
        pay(&mut abandoned, ManaPaymentChoice::Cancel),
        MagicOutcome::DecisionAborted
    ));
    assert_eq!(abandoned.state.canonical_hash(), original);
    assert!(matches!(
        pay(
            &mut engine,
            ManaPaymentChoice::Pay(PaymentSelection {
                sources: caster_sources,
                ..Default::default()
            })
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(current_stage(&engine), Some(AssistManaStage::Contribution));
    assert_eq!(engine.pending_payment().unwrap().player, assistant);
    assert!(engine.pending_payment().unwrap().sources.is_empty());
    assert!(matches!(
        pay(
            &mut engine,
            ManaPaymentChoice::Contribute {
                amount: 2,
                payment: PaymentSelection::default()
            }
        ),
        MagicOutcome::Rejected(CommandRejection::CannotPay)
    ));
    assert_eq!(current_stage(&engine), Some(AssistManaStage::Contribution));
    assert!(matches!(
        pay(
            &mut engine,
            ManaPaymentChoice::Contribute {
                amount: 1,
                payment: PaymentSelection::default()
            }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(engine.pending_payment().unwrap().player, caster);
    assert_eq!(engine.state.canonical_hash(), original);
    let outcome = pay(
        &mut engine,
        ManaPaymentChoice::Pay(PaymentSelection::default()),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.stack_objects().len(), 1);
}
