//! Composed production IR must keep one source offer and its complete output.
use super::*;
use crate::game::analysis::recipient_payment_prefix_tests::Fixture;
use crate::game::test_support::Driver;
use crate::{CardPack, MagicCommand, ManaPaymentChoice, PaymentSelection, VisibleActionKind};
use vizier_content_magic::ManaColor;
use vizier_core::{PlayerId, ValidateDomain};
use vizier_rules::{ActionKind, Capability, Operation, QueryKind, Register, ValueType};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000992","name":"Query Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {G}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000993","name":"Pair Cost","layout":"normal","mana_cost":"{R}{G}","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#,
);

#[derive(Clone, Copy)]
enum Production {
    Multiple,
    Empty,
    Unavailable,
}

fn fixture(production: Production) -> Fixture {
    let original = CardPack::from_json_lines(CARDS).expect("source pack");
    let mut catalog = original.catalog().clone();
    let program = catalog
        .programs
        .iter_mut()
        .find(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        ..
                    }
                )
            })
        })
        .expect("mana program");
    match production {
        Production::Empty => {
            program.operations = vec![Operation::Return];
            program.required_capabilities.clear();
        }
        Production::Unavailable => {
            let source = Register::new(5, ValueType::Object);
            program.parameters.push(source);
            program.required_capabilities.insert(Capability::StateQuery);
            program.operations.insert(
                0,
                Operation::Query {
                    out: Register::new(6, ValueType::Int),
                    // No basic-land-type choice was made for this source. An undefined
                    // power is zero under CR 208.5 and is not unavailable information.
                    kind: QueryKind::ObjectChosenBasicLandType,
                    inputs: vec![source],
                },
            );
        }
        Production::Multiple => {
            assert_eq!(program.operations.pop(), Some(Operation::Return));
            let kind = Register::new(3, ValueType::Int);
            let amount = Register::new(4, ValueType::Int);
            program.operations.extend([
                Operation::ConstInt {
                    out: kind,
                    value: ManaColor::Red as i64,
                },
                Operation::ConstInt {
                    out: amount,
                    value: 2,
                },
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs: vec![program.parameters[0], kind, amount],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]);
        }
    }
    original
        .ruleset()
        .verify(program)
        .expect("composed program");
    let hash = catalog.canonical_hash();
    let pack = CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash)
        .expect("typed pack");
    let cards = [
        ("Query Device", crate::state::ZoneKind::Battlefield),
        ("Pair Cost", crate::state::ZoneKind::Hand),
    ]
    .map(|(name, zone)| crate::PuzzleCard {
        definition: pack.id_for_name(name).expect("card"),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    Fixture::with_cards(pack, cards)
}

fn limits() -> PaymentPlanningLimits {
    PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..PaymentPlanningLimits::default()
    }
}

#[test]
fn multi_unit_standalone_offer_previews_every_resource_without_mutation() {
    let fixture = fixture(Production::Multiple);
    let before = fixture.engine.serialization_record();
    let view = fixture.view();
    let offer = view
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .expect("composed source offer");
    assert_eq!(offer.mana_kind, None, "output is not an input choice");
    let preparation = prepare_recipient_interactions(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &[], 1, [4; 32]),
        view.view(),
        limits(),
    )
    .expect("preparation");
    let mana = preparation
        .mana
        .iter()
        .find(|entry| entry.offer_id == offer.id)
        .expect("standalone preview");
    let after = mana.after.as_ref().expect("resources");
    assert_eq!(after.players[0].mana.green, 1);
    assert_eq!(after.players[0].mana.red, 2);
    assert!(after.permanents[0].tapped);
    assert_eq!(fixture.engine.serialization_record(), before);
}

#[test]
fn multi_unit_manual_source_quote_and_whole_pay_keep_one_activation() {
    let mut fixture = fixture(Production::Multiple);
    let payment = fixture.cast("Pair Cost");
    let before = fixture.engine.serialization_record();
    let view = fixture.view();
    let offers = &view.view().payment.as_ref().expect("payment").sources;
    let [offer] = offers.as_slice() else {
        panic!("one physical source: {offers:?}")
    };
    assert_eq!(offer.output, "{G} + {R}{R}");
    assert_eq!(offer.mana_kind, None);
    let quote = fixture.quote(&[offer.id]).expect("selected prefix");
    assert_eq!(quote.selected.payment_available.green, 1);
    assert_eq!(quote.selected.payment_available.red, 2);
    assert!(quote.selected.remaining.is_empty());
    let report = fixture.plan(&[offer.id]).expect("whole payment");
    let plan = report.plan.expect("payable");
    let [step] = plan.decision.steps.as_slice() else {
        panic!("one whole Pay")
    };
    let SimulationActionKind::Pay(selection) = &step.kind else {
        panic!("Pay")
    };
    assert_eq!(selection.sources.len(), 1);
    assert!(!report.truncated);
    assert_eq!(fixture.engine.serialization_record(), before);
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    Driver::new().commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: vec![activation],
                ..PaymentSelection::default()
            }),
        },
    );
    let after = fixture.engine.project(PlayerId(1));
    assert!(after.battlefield[0].tapped);
    assert_eq!(after.players[0].mana.green, 0);
    assert_eq!(after.players[0].mana.red, 1);
}

#[test]
fn payment_keeps_the_triggered_mana_kind_chosen_from_player_view() {
    use crate::state::ManaKind;
    use vizier_core::{ActorId, ClientCommandId};

    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"97159138-c34b-416e-b079-5c952383a243","name":"Mana Flare","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Whenever a player taps a land for mana, that player adds one mana of any type that land produced."}"#,
        "\n",
        r#"{"oracle_id":"189fc8f4-17ac-4f1d-82c8-8401445bdaf4","name":"Azorius Chancery","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped.\nWhen this land enters, return a land you control to its owner's hand.\n{T}: Add {W}{U}."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000994","name":"Blue Cost","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Draw a card."}"#,
    )).expect("test cards");
    for (kind, white, blue) in [(ManaKind::White, 2, 0), (ManaKind::Blue, 1, 1)] {
        let mut fixture = Fixture::with_pack(
            pack.clone(),
            &["Blue Cost"],
            &["Azorius Chancery", "Mana Flare"],
        );
        fixture.cast("Blue Cost");
        let (view, mut projection) = fixture.view_with_projection();
        let [offer] = view.view().payment.as_ref().unwrap().sources.as_slice() else {
            panic!("one source offer for Azorius Chancery");
        };
        assert_eq!(offer.triggered_mana_options.len(), 2);
        let option = offer
            .triggered_mana_options
            .iter()
            .find(|option| option.produced_kind == Some(kind))
            .expect("offered produced kind");
        let selection = [(
            crate::AnalysisHandle(offer.source.unwrap()),
            vec![SemanticTriggeredManaSelection {
                source: crate::AnalysisHandle(option.source),
                ability: option.ability,
                amount: option.amount,
                produced_kind: Some(kind),
            }],
        )]
        .into_iter()
        .collect();
        let before = fixture.engine.serialization_record();
        let request =
            view.recipient()
                .search_request(&RecipientPaymentFactsSource, &[], 1, [4; 32]);
        let report = plan_recipient_payment_with_triggered_mana(
            &pack,
            &request,
            view.view(),
            &[offer.id],
            &selection,
            limits(),
        )
        .expect("independent payment quote");
        assert_eq!(fixture.engine.serialization_record(), before);
        let plan = report.plan.expect("payable");
        let [pay] = plan.decision.steps.as_slice() else {
            panic!("one whole payment")
        };
        let SimulationActionKind::Pay(paid) = &pay.kind else {
            panic!("Pay")
        };
        assert_eq!(paid.triggered_mana, selection);
        let (meta, command) = fixture
            .engine
            .player_view_dispatch(&mut projection, pay, ActorId(101), ClientCommandId(999))
            .expect("host-bound payment");
        assert!(matches!(
            fixture.engine.submit(meta, command),
            crate::MagicOutcome::Committed(_)
        ));
        let after = fixture.engine.project(PlayerId(1));
        assert_eq!(after.players[0].mana.white, white);
        assert_eq!(after.players[0].mana.blue, blue);
    }
}

#[test]
fn multi_unit_cached_production_matches_the_native_commit() {
    let mut fixture = fixture(Production::Multiple);
    fixture
        .engine
        .set_execution_mode(crate::ExecutionMode::Checked);
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    let before = fixture.engine.serialization_record();
    for _ in 0..2 {
        let production = fixture
            .engine
            .mana_production(activation)
            .expect("production");
        assert_eq!(production.units().len(), 2);
        assert_eq!(fixture.engine.checked_mana_unit(activation), Ok(None));
        assert_eq!(
            fixture
                .engine
                .checked_mana_units(activation)
                .expect("full production"),
            production.units()
        );
        fixture
            .engine
            .validate_recipient_payment_mana_queries(PlayerId(1))
            .expect("cost admission");
    }
    assert_eq!(fixture.engine.serialization_record(), before);
    Driver::new().commit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    let after = fixture.engine.project(PlayerId(1));
    assert_eq!(after.players[0].mana.green, 1);
    assert_eq!(after.players[0].mana.red, 2);
    assert!(after.battlefield[0].tapped);
}

#[test]
fn known_empty_production_still_has_no_source_offer() {
    let mut standalone = fixture(Production::Empty);
    let before = standalone.engine.serialization_record();
    let view = standalone.view();
    let offer = view
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .expect("zero output still permits paying the activation's tap cost");
    assert_eq!(offer.label, "Add no mana");
    let activation = standalone.engine.available_mana_abilities(PlayerId(1))[0];
    assert!(
        standalone
            .engine
            .mana_production(activation)
            .expect("known empty")
            .units()
            .is_empty()
    );
    standalone
        .engine
        .validate_recipient_payment_mana_queries(PlayerId(1))
        .expect("no failed query");
    assert_eq!(standalone.engine.serialization_record(), before);
    // A standalone action and a source capable of paying a cost are distinct.
    assert!(
        view.view()
            .actions
            .iter()
            .all(|offer| offer.kind != VisibleActionKind::CastSpell)
    );
    let card = standalone.engine.objects_in(
        standalone
            .engine
            .location(crate::state::ZoneKind::Hand, Some(PlayerId(1))),
    )[0];
    let mut driver = Driver::new();
    driver.rejected(
        &mut standalone.engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: card },
        crate::CommandRejection::CannotPay,
    );
    driver.commit(
        &mut standalone.engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility { activation },
    );
    let after = standalone.engine.project(PlayerId(1));
    assert!(after.battlefield[0].tapped);
    assert_eq!(after.players[0].mana.green, 0);
}

fn controlled_payment(production: Production) -> Fixture {
    let mut fixture = fixture(production);
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    let game = fixture
        .engine
        .state
        .instances
        .get_mut(fixture.engine.state.root_game)
        .expect("root");
    game.decision_authority.insert(
        PlayerId(1),
        crate::state::DecisionAuthority::ControlledBy {
            player: PlayerId(2),
            source: crate::state::ObjectReference::Live(activation.source),
        },
    );
    game.players.get_mut(&PlayerId(1)).unwrap().life = 17.into();
    game.players.get_mut(&PlayerId(2)).unwrap().life = 8.into();
    fixture
        .engine
        .state
        .validate()
        .expect("controlled topology");
    if !matches!(production, Production::Unavailable) {
        fixture.cast("Pair Cost");
        return fixture;
    }
    // The failing program cannot pass ordinary affordability. This fixture
    // exercises query admission only, without claiming a resumable command.
    let card = fixture.engine.objects_in(
        fixture
            .engine
            .location(crate::state::ZoneKind::Hand, Some(PlayerId(1))),
    )[0];
    let meta = Driver::new().meta(&fixture.engine, PlayerId(1));
    assert!(matches!(
        fixture
            .engine
            .suspend_for_payment(meta, card, &crate::state::StackChoices::default()),
        crate::MagicOutcome::SuspendedPayment(_)
    ));
    fixture
}

#[test]
fn controlled_payment_validates_the_payers_sources_not_the_authoritys() {
    let fixture = controlled_payment(Production::Unavailable);
    let activation = fixture.engine.available_mana_abilities(PlayerId(1))[0];
    assert_eq!(
        fixture.engine.mana_production(activation),
        Err(crate::EngineFault::ProgramEvaluation)
    );
    let position = PaymentPosition::from_engine(fixture.engine);
    assert_eq!(position.actor(), PlayerId(2));
    assert!(
        position
            .engine()
            .available_mana_abilities(PlayerId(2))
            .is_empty()
    );
    let before = position.engine().serialization_record();
    assert_eq!(
        super::recipient_payment::validate_cost_queries(
            &position,
            PaymentOutcomeScope::CostBoundary
        ),
        Err(SimulationError::RulesFault(
            crate::EngineFault::ProgramEvaluation
        ))
    );
    assert_eq!(position.engine().serialization_record(), before);
}

#[test]
fn controlled_payment_ranks_the_payer_and_compares_the_same_whole_pay() {
    let fixture = controlled_payment(Production::Multiple);
    let mut projection = crate::ViewerProjection::for_player_view(PlayerId(2), 9);
    let view = fixture.engine.project_with(&mut projection);
    let bindings = view
        .zones
        .iter()
        .flat_map(|zone| zone.cards.iter().map(|card| card.handle))
        .chain(
            view.players
                .iter()
                .flat_map(|player| player.hand.iter().map(|card| card.handle)),
        )
        .chain(view.battlefield.iter().map(|card| card.handle))
        .map(|handle| (AnalysisHandle(handle), projection.resolve(handle).unwrap()))
        .collect();
    let position = PaymentPosition::new(fixture.engine, 0, bindings);
    assert_eq!(position.actor(), PlayerId(2));
    assert_eq!(position.payer(), PlayerId(1));
    let before = position.engine().serialization_record();
    let mut comparison = None;
    let report = super::recipient_payment::plan_position_with(
        &position,
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
        |root, pay, settled| {
            comparison = super::recipient_payment_comparison::key(root, pay, settled, &view);
        },
    )
    .expect("controlled payment");
    assert!(report.plan.is_some(), "payable controlled cost: {report:?}");
    let plan = report.plan.unwrap();
    assert!(!report.truncated);
    assert_eq!(plan.life_after, 17, "resource results belong to the payer");
    assert!(
        comparison.is_some(),
        "the authority can compare the payer's payment"
    );
    let [pay] = plan.decision.steps.as_slice() else {
        panic!("one atomic Pay")
    };
    assert_eq!(pay.player, PlayerId(2), "commands remain authority-bound");
    let PaymentTransition::Complete {
        position: settled, ..
    } = position.fork_after(pay, 65_536).expect("production Pay")
    else {
        panic!("complete Pay")
    };
    assert_eq!(settled.engine().player(PlayerId(1)).unwrap().life.get(), 17);
    assert_eq!(settled.engine().player(PlayerId(2)).unwrap().life.get(), 8);
    assert_eq!(
        super::recipient_payment_comparison::key(&position, pay, &settled, &view),
        comparison,
        "the same recipient-bound selection retains its comparison"
    );
    assert_eq!(position.engine().serialization_record(), before);
}
