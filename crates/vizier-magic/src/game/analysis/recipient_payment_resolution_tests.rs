//! Resolution costs cannot substitute for targets or price hidden outcomes.
use super::*;
use crate::game::analysis::recipient_payment_prefix_tests::Fixture;
use crate::game::test_support::Driver;
use crate::state::{StackChoices, VariableId};
use crate::{MagicCommand, MagicOutcome, Target};
use std::sync::OnceLock;
use vizier_core::{ActorId, CheckedI64, ClientCommandId};

#[derive(Clone, Copy, Debug)]
enum Scene {
    Draw,
    Untap,
    Counter,
}

fn pending(scene: Scene, twin: bool) -> Fixture {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-resolution-payments.jsonl"
            ))
            .expect("generic payment fixture");
            CardPack::from_json_lines(&source).expect("generic payment pack")
        })
        .clone();
    let (owner, spell) = match scene {
        Scene::Draw => ("Payment Draw Observer", "Payment Destruction"),
        Scene::Untap => ("Payment Untap Observer", "Payment Red Spell"),
        Scene::Counter => ("Payment Counter Owner", "Payment Blank Spell"),
    };
    let specification = [
        (owner, PlayerId(1), ZoneKind::Battlefield, false),
        (spell, PlayerId(1), ZoneKind::Hand, false),
        ("Payment Body", PlayerId(2), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        (
            "Forest",
            PlayerId(1),
            ZoneKind::Battlefield,
            matches!(scene, Scene::Draw | Scene::Untap),
        ),
        ("Forest", PlayerId(1), ZoneKind::Library, false),
        (
            if twin { "Mountain" } else { "Forest" },
            PlayerId(1),
            ZoneKind::Library,
            false,
        ),
    ];
    let mut cards: Vec<_> = specification
        .into_iter()
        .map(|(name, player, zone, tapped)| crate::PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: player,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    if matches!(scene, Scene::Counter) {
        cards.push(crate::PuzzleCard {
            definition: pack.id_for_name(owner).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    }
    let mut fixture = Fixture::with_cards(pack, cards);
    let mut driver = Driver::new();
    let engine = &mut fixture.engine;
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let target = match scene {
        Scene::Draw => engine.objects_in(engine.location(ZoneKind::Battlefield, None))[1],
        Scene::Untap => *engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .last()
            .unwrap(),
        Scene::Counter => spell,
    };
    if matches!(scene, Scene::Draw) {
        driver.cast_target(engine, PlayerId(1), spell, Target::Object(target));
    } else {
        let outcome = driver.submit(
            engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: spell },
            String::new(),
        );
        match outcome {
            MagicOutcome::Suspended(decision) => driver.commit(
                engine,
                PlayerId(1),
                decision.choose_single(Target::Object(target)).unwrap(),
            ),
            MagicOutcome::Committed(_) => driver.next_command += 1,
            other => panic!("{scene:?} cast: {other:?}"),
        }
    }
    if matches!(scene, Scene::Counter) {
        let target = engine.stack_objects()[0];
        let sources: Vec<_> = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|source| engine.card_definition(*source) == engine.pack.id_for_name(owner))
            .collect();
        for source in sources {
            let outcome = driver.submit(
                engine,
                PlayerId(1),
                MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source,
                        ability_ordinal: 0,
                    },
                },
                String::new(),
            );
            let MagicOutcome::Suspended(decision) = outcome else {
                panic!("counter target: {outcome:?}");
            };
            driver.commit(
                engine,
                PlayerId(1),
                decision.choose_single(Target::Object(target)).unwrap(),
            );
        }
    }
    for _ in 0..12 {
        if engine.pending_payment().is_some() {
            return fixture;
        }
        if let Some(decision) = engine.pending_target_decision() {
            let next_command = driver.next_command;
            driver.next_command = engine.pending_command_id().unwrap().0;
            driver.commit(
                engine,
                decision.player,
                decision.choose_single(Target::Object(target)).unwrap(),
            );
            driver.next_command = driver.next_command.max(next_command);
            continue;
        }
        let outcome = driver.pass_holder(engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedPayment(_)
                    | MagicOutcome::Suspended(_)
            ),
            "{scene:?}: {outcome:?}"
        );
    }
    panic!("{scene:?} did not offer a resolution payment");
}

fn limits() -> PaymentPlanningLimits {
    PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..PaymentPlanningLimits::default()
    }
}

#[test]
fn resolution_payment_checkpoints_keep_cost_and_target_choices_separate() {
    for scene in [Scene::Draw, Scene::Untap, Scene::Counter] {
        let fixture = pending(scene, false);
        let engine = fixture.engine;
        engine.validate_in_flight().expect("native payment cursor");
        let restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("native payment checkpoint");
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let cursor = engine.in_flight.as_ref().unwrap();
        let InFlightStage::Payment(choices) = &cursor.stage else {
            panic!("payment");
        };
        assert_eq!(choices, &StackChoices::default());
        let crate::state::ObjectRole::StackAbility(ability) = &engine
            .state
            .active_object(cursor.subject.object())
            .unwrap()
            .role
        else {
            panic!("ability");
        };
        if !matches!(scene, Scene::Draw) {
            assert!(!ability.choices.target_groups.is_empty());
        }
        for forgery in 0..4 {
            let mut forged = engine.clone();
            let cursor = forged.in_flight.as_mut().unwrap();
            let InFlightStage::Payment(choices) = &mut cursor.stage else {
                unreachable!();
            };
            match forgery {
                0 => choices.times_kicked = 1,
                1 => {
                    choices.variables.insert(VariableId(0), CheckedI64::new(1));
                }
                2 => {
                    choices.target_groups = ability.choices.target_groups.clone();
                    if choices.target_groups.is_empty() {
                        choices.modes.push(crate::state::ModeId(1));
                    }
                }
                3 => cursor.decision_player = PlayerId(2),
                _ => unreachable!(),
            }
            cursor.refresh_hash();
            assert!(
                forged.validate_in_flight().is_err(),
                "{scene:?} forgery {forgery}"
            );
            assert!(
                MagicEngine::from_serialization_record(
                    forged.pack.clone(),
                    forged.serialization_record()
                )
                .is_err()
            );
        }
        if matches!(scene, Scene::Counter) {
            let lower = engine
                .stack_objects()
                .iter()
                .copied()
                .find(|object| {
                    *object != cursor.subject.object()
                        && matches!(
                            engine.state.active_object(*object).unwrap().role,
                            crate::state::ObjectRole::StackAbility(_)
                        )
                })
                .expect("another eligible payment ability below the resolving one");
            let mut forged = engine.clone();
            let cursor = forged.in_flight.as_mut().unwrap();
            cursor.subject = InFlightSubject::ResolutionAbility(lower);
            cursor.refresh_hash();
            assert!(forged.validate_in_flight().is_err());
            assert!(
                MagicEngine::from_serialization_record(
                    forged.pack.clone(),
                    forged.serialization_record()
                )
                .is_err()
            );
        }
    }
}

#[test]
fn resolution_cost_plans_ignore_unrevealed_draw_outcomes() {
    let mut first = None;
    for twin in [false, true] {
        let fixture = pending(Scene::Draw, twin);
        let (view, mut projection) = fixture.view_with_projection();
        assert!(view.recipient().graph().visible_library.is_empty());
        let pack = fixture.engine.pack.clone();
        let before = fixture.engine.serialization_record();
        drop(fixture);
        let source = crate::RecipientPaymentFactsSource;
        // This checks the unknown draw boundary, not all permutations of
        // interchangeable mana sources. Pin the same public payment in twins.
        let mut sources = BTreeSet::new();
        let selected = view
            .view()
            .payment
            .as_ref()
            .unwrap()
            .sources
            .iter()
            .filter(|offer| offer.source.is_some_and(|source| sources.insert(source)))
            .take(3)
            .map(|offer| offer.id)
            .collect::<Vec<_>>();
        assert_eq!(selected.len(), 3);
        let report = crate::plan_recipient_payment_with_picks(
            &pack,
            &view.recipient().search_request(&source, &[], 1, [19; 32]),
            view.view(),
            &selected,
            limits(),
        )
        .expect("cost-only payment from recipient facts");
        assert!(!report.truncated, "{report:?}");
        assert_eq!(
            report.candidates, 1,
            "one fixed payment, no source-order search"
        );
        let plan = report.plan.expect("whole Pay");
        assert_eq!(plan.life_after, 20);
        assert_eq!(plan.opportunities, None);
        assert!(!plan.assumes_no_responses);
        if let Some((graph, decision)) = &first {
            assert_eq!(view.recipient().graph(), graph);
            assert_eq!(&plan.decision, decision);
        } else {
            first = Some((view.recipient().graph().clone(), plan.decision.clone()));
        }
        let [pay] = plan.decision.steps.as_slice() else {
            panic!("one whole Pay");
        };
        let mut host = MagicEngine::from_serialization_record(pack, before).unwrap();
        let (meta, command) = host
            .player_view_dispatch(&mut projection, pay, ActorId(101), ClientCommandId(999))
            .expect("host-bound payment");
        assert!(matches!(
            host.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
        let hand = host.objects_in(host.location(ZoneKind::Hand, Some(PlayerId(1))));
        assert_eq!(hand.len(), 1, "issued Pay still resolves the draw");
        assert_eq!(
            host.card_definition(hand[0]),
            host.pack
                .id_for_name(if twin { "Mountain" } else { "Forest" })
        );
    }
}

#[test]
fn resolution_cost_preview_stops_before_targeted_effect_and_native_pay_continues() {
    let fixture = pending(Scene::Untap, false);
    let (view, mut projection) = fixture.view_with_projection();
    let target = view
        .view()
        .battlefield
        .iter()
        .find(|row| row.tapped)
        .unwrap()
        .handle;
    let source = crate::RecipientPaymentFactsSource;
    let request = view.recipient().search_request(&source, &[], 1, [20; 32]);
    let root = PaymentPosition::from_request(
        &fixture.engine.pack,
        &request,
        PaymentOutcomeScope::CostBoundary,
    )
    .unwrap();
    let object = root.root_bindings()[&crate::AnalysisHandle(target)];
    let report = plan_position_with(&root, limits(), |_, _, settled| {
        assert!(settled.engine().project(PlayerId(1)).battlefield.iter().any(|row| row.tapped));
        assert!(matches!(&settled.engine().state.active_object(object).unwrap().role, crate::state::ObjectRole::Permanent(permanent) if permanent.tapped), "payment preview must not run the untap");
    }).unwrap();
    let plan = report.plan.expect("targeted fixed payment");
    let [pay] = plan.decision.steps.as_slice() else {
        panic!("whole Pay");
    };
    let mut engine = fixture.engine;
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, pay, ActorId(101), ClientCommandId(999))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let target = projection.resolve(target).unwrap();
    assert!(
        matches!(&engine.state.active_object(target).unwrap().role, crate::state::ObjectRole::Permanent(permanent) if !permanent.tapped),
        "host payment still executes the targeted effect"
    );
}

#[test]
fn resolution_payment_search_charges_actual_work_and_keeps_source_orders() {
    let fixture = pending(Scene::Draw, false);
    let before = fixture.engine.serialization_record();
    let view = fixture.view();
    let source = crate::RecipientPaymentFactsSource;
    let request = view.recipient().search_request(&source, &[], 1, [21; 32]);
    let bounded = PaymentPlanningLimits {
        max_rules_work: 4096,
        ..limits()
    };
    let report = crate::plan_recipient_payment_with_picks(
        &fixture.engine.pack,
        &request,
        view.view(),
        &[],
        bounded,
    )
    .expect("bounded search charges actual cost mutations");
    assert!(report.plan.is_some());
    assert!(!report.truncated, "{report:?}");
    assert_eq!(
        report.candidates, 6,
        "retain all six orders of the three untapped mana sources: {report:?}"
    );
    for max_rules_work in [1, 2, 3] {
        let exhausted = crate::plan_recipient_payment_with_picks(
            &fixture.engine.pack,
            &request,
            view.view(),
            &[],
            PaymentPlanningLimits {
                max_rules_work,
                ..bounded
            },
        )
        .expect("an exhausted budget is incomplete, not unaffordable");
        assert!(exhausted.truncated);
        assert!(exhausted.plan.is_none());
    }
    assert_eq!(fixture.engine.serialization_record(), before);
}

/// The search after the payment reads the library, so a payment plan must end
/// at the mana.
#[test]
fn an_announced_amount_is_a_mana_only_resolution_payment() {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a001","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a002","name":"Amount Seeker","layout":"normal","mana_cost":"{G}","type_line":"Creature — Goblin","power":"1","toughness":"1","oracle_text":"When this creature enters, you may pay {X}. If you do, search your library for an artifact card with mana value X or less, put that card onto the battlefield, then shuffle."}"#,
        "\n",
    ))
    .expect("amount payment pack");
    let cards = [
        ("Amount Seeker", ZoneKind::Hand),
        ("Forest", ZoneKind::Battlefield),
        ("Forest", ZoneKind::Battlefield),
        ("Forest", ZoneKind::Library),
    ]
    .into_iter()
    .map(|(name, zone)| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut fixture = Fixture::with_cards(pack, cards);
    let payment = fixture.cast("Amount Seeker");
    let Fixture {
        mut engine,
        mut driver,
        ..
    } = fixture;
    let cast = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::AutoPay {
                sacrifices: Vec::new(),
            },
        },
        String::new(),
    );
    assert!(matches!(cast, MagicOutcome::Committed(_)), "{cast:?}");
    driver.next_command += 1;
    let mut outcome = driver.pass_holder(&mut engine);
    for _ in 0..12 {
        outcome = match outcome {
            MagicOutcome::SuspendedVariables(variable) => driver.submit(
                &mut engine,
                PlayerId(1),
                MagicCommand::ChooseVariables {
                    decision_id: variable.id,
                    decision_revision: variable.expected_revision,
                    variables: vec![crate::VariableSelection {
                        variable: VariableId(0),
                        value: 1.into(),
                    }],
                },
                String::new(),
            ),
            MagicOutcome::Committed(_) => driver.pass_holder(&mut engine),
            MagicOutcome::SuspendedPayment(_) => break,
            other => panic!("amount payment: {other:?}"),
        };
    }
    assert!(engine.pending_payment().is_some());
    assert!(engine.has_mana_only_resolution_payment());
}
