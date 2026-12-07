//! Payment continuations for visible triggered and activated abilities.
use super::*;
use crate::{AnalysisHandle, SemanticReferenceGraph};
use vizier_core::ObjectId;

const PHANTASMAL: &str = "00000000-0000-4000-8000-000000000054";
const PHANTASMAL_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000054","name":"Any Phantasmal Upkeep","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Illusion","oracle_text":"Flying\nAt the beginning of your upkeep, sacrifice this creature unless you pay {U}.","power":"4","toughness":"1","keywords":["Flying"]}"#;
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const ATOG: &str = "3095f2cf-05c3-4381-929f-c526b6fc30a7";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/supported-playtest.vzc"
));
const CHANNEL: &str = "d1b815d1-2848-40d4-a555-66822d1becbc";
const HOWLING_MINE: &str = "d26b27db-a567-4631-b4b6-7294222fbdd1";
const PAID_ANY_COLOR: &str = "00000000-0000-4000-8000-0000000003a1";
const PAID_ANY_COLOR_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-0000000003a1","name":"Paid Any-Color Source","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}, {T}, Pay 1 life: Add one mana of any color.","keywords":[],"produced_mana":["B","G","R","U","W"]}"#;
const PAID_ISLAND_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-0000000003a2","name":"Paid Island","layout":"normal","mana_cost":"","type_line":"Land — Island","oracle_text":"{1}, {T}: Add {U}.","produced_mana":["U"]}"#;
const SNOWFALL_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-0000000003a3","name":"Test Snowfall","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Whenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs."}"#;

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

#[test]
fn paid_mana_color_survives_recipient_payment_rebinding() {
    use crate::game::test_support::{CARDS, oracle_fixture_pack};
    use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference};

    let pack = oracle_fixture_pack(&format!("{PAID_ANY_COLOR_CARD}\n{CARDS}"));
    let source_definition = pack.id_for_oracle(PAID_ANY_COLOR).expect("source");
    let forest_definition = pack.id_for_oracle(FOREST).expect("forest");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([170; 16]),
        [170; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [source_definition, forest_definition]
                .into_iter()
                .map(|definition| crate::PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .expect("puzzle");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(source_definition))
        .copied()
        .expect("source");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("payer")
        .mana
        .push(ManaUnit {
            kind: ManaKind::Green,
            amount: 1.into(),
            source: ObjectReference::Live(source),
            produced_by: vizier_core::EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 1),
            MagicCommand::ActivateManaAbility {
                activation: crate::ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: Some(ManaKind::Blue),
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    assert_eq!(
        projected_view(&engine, PlayerId(1)).recipient().graph(),
        &graph
    );
    assert_eq!(
        graph
            .pending_payment
            .as_ref()
            .expect("payment")
            .mana_ability
            .as_ref()
            .expect("mana ability")
            .activation
            .mana_kind,
        Some(ManaKind::Blue)
    );
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([171; 16]),
        [171; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent payment root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1))
            .expect("root graph"),
        graph
    );
    let mut forged = graph.clone();
    forged
        .pending_payment
        .as_mut()
        .unwrap()
        .mana_ability
        .as_mut()
        .unwrap()
        .activation
        .mana_kind = Some(ManaKind::Colorless);
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([172; 16]),
            [172; 32],
            engine.card_pack().clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    for game in [&mut engine, &mut root] {
        let payment = game.pending_payment().expect("payment");
        assert!(matches!(
            game.submit(
                meta(game, PlayerId(1), 1),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                }
            ),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(game.player(PlayerId(1)).expect("payer").life.get(), 19);
        assert_eq!(
            game.player(PlayerId(1)).expect("payer").mana[0].kind,
            ManaKind::Blue
        );
    }
}

#[test]
fn optional_triggered_mana_selection_survives_payment_rebinding() {
    use crate::game::test_support::{CARDS, oracle_fixture_pack};
    use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference};

    let pack = oracle_fixture_pack(&format!("{PAID_ISLAND_CARD}\n{SNOWFALL_CARD}\n{CARDS}"));
    let island = pack.id_for_name("Paid Island").expect("island");
    let snowfall = pack.id_for_name("Test Snowfall").expect("snowfall");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([180; 16]),
        [180; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [island, snowfall, forest]
                .into_iter()
                .map(|definition| crate::PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .expect("puzzle");
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let source = battlefield
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(island))
        .expect("paid island");
    let forest_source = battlefield
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(forest))
        .expect("forest");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("payer")
        .mana
        .push(ManaUnit {
            kind: ManaKind::Green,
            amount: 1.into(),
            source: ObjectReference::Live(forest_source),
            produced_by: vizier_core::EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
    let activation = crate::ManaAbilityActivation {
        source,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    let accepted = engine
        .optional_triggered_mana_selections(activation)
        .expect("optional mana");
    assert_eq!(accepted.len(), 1);
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateManaAbilityWithTriggeredMana {
            activation,
            accepted: accepted.clone(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    assert_eq!(
        projected_view(&engine, PlayerId(1)).recipient().graph(),
        &graph
    );
    let selected = graph
        .pending_payment
        .as_ref()
        .expect("payment")
        .mana_ability
        .as_ref()
        .expect("mana ability")
        .triggered_mana
        .as_ref()
        .expect("explicit selection");
    assert_eq!(selected.len(), 1);
    let forest_handle = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(forest))
        .expect("forest row")
        .handle;
    let mut forged = graph.clone();
    forged
        .pending_payment
        .as_mut()
        .expect("payment")
        .mana_ability
        .as_mut()
        .expect("mana ability")
        .triggered_mana
        .as_mut()
        .expect("selection")[0]
        .source = forest_handle;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([182; 16]),
            [182; 32],
            pack.clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([181; 16]),
        [181; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent payment root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1))
            .expect("root graph"),
        graph
    );
    for game in [&mut engine, &mut root] {
        let payment = game.pending_payment().expect("payment");
        let outcome = game.submit(
            meta(game, PlayerId(1), 1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let mana = &game.player(PlayerId(1)).expect("payer").mana;
        assert_eq!(mana.len(), 2);
        assert!(mana.iter().any(|unit| !unit.restrictions.is_empty()));
    }
}

#[test]
fn staged_floating_mana_rebinds_to_the_ordered_recipient_pool() {
    use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference};

    let pack = crate::game::test_support::supported_playtest_pack();
    let mine = pack.id_for_oracle(HOWLING_MINE).expect("Howling Mine");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([167; 16]),
        [167; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [(mine, ZoneKind::Hand), (forest, ZoneKind::Battlefield)]
                .into_iter()
                .map(|(definition, zone)| crate::PuzzleCard {
                    definition,
                    owner: PlayerId(1),
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .expect("puzzle");
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let player = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("payer");
    player.mana.push(ManaUnit {
        kind: ManaKind::Green,
        amount: 3.into(),
        source: ObjectReference::Live(source),
        produced_by: vizier_core::EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    });
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 1),
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let initial_view = projected_view(&engine, PlayerId(1));
    assert_changed_decision_rejected(
        &pack,
        &initial_view,
        "decision.payment.options",
        |visible| {
            visible.payment.as_mut().expect("payment").floating[0].id += 1;
        },
    );
    for _ in 0..2 {
        assert!(matches!(
            engine.stage_payment_for_fixture(crate::PaymentPart::Floating(0)),
            MagicOutcome::SuspendedPayment(_)
        ));
    }
    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("staged graph");
    assert_eq!(
        graph.pending_payment.as_ref().unwrap().selected_floating,
        [0, 0]
    );
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([168; 16]),
        [168; 32],
        pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent floating payment root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1))
            .expect("root graph"),
        graph
    );
    let mut forged = graph.clone();
    forged.pending_payment.as_mut().unwrap().selected_floating[0] = 99;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([169; 16]),
            [169; 32],
            pack.clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let mut forged_offers = graph.clone();
    forged_offers
        .pending_payment
        .as_mut()
        .unwrap()
        .choosable_floating = vec![99];
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([169; 16]),
            [169; 32],
            pack.clone(),
            &forged_offers,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let view = projected_view(&engine, PlayerId(1));
    let mut forged_view_graph = view.recipient().graph().clone();
    forged_view_graph
        .pending_payment
        .as_mut()
        .unwrap()
        .selected_floating[0] = 99;
    let checkpoint = crate::RecipientCheckpoint::new(
        view.recipient().knowledge().clone(),
        forged_view_graph,
        view.recipient().rights().clone(),
    )
    .expect("structural checkpoint");
    assert_eq!(
        crate::PlayerView::from_parts(
            &pack,
            view.match_id(),
            view.projection_epoch(),
            view.view().clone(),
            checkpoint,
            (
                view.text_recipes().clone(),
                view.trigger_text_recipes().clone(),
            ),
            view.decision_parent(),
        ),
        Err(crate::PlayerViewError::InconsistentFact(
            "payment.selected_floating"
        ))
    );
}

#[test]
fn channel_payment_uses_graph_local_effect_handles_after_root_rebinding() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let channel = pack.id_for_oracle(CHANNEL).expect("Channel");
    let mine = pack.id_for_oracle(HOWLING_MINE).expect("Howling Mine");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let card = |definition, zone| crate::PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(channel, ZoneKind::Hand),
        card(channel, ZoneKind::Hand),
        card(mine, ZoneKind::Hand),
    ];
    cards.extend((0..4).map(|_| card(forest, ZoneKind::Battlefield)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([161; 16]),
        [161; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    for iteration in 0..2 {
        let spell = *engine
            .objects_in(hand)
            .iter()
            .find(|object| engine.card_definition(**object) == Some(channel))
            .expect("Channel in hand");
        let MagicOutcome::SuspendedPayment(payment) = engine.submit(
            meta(&engine, PlayerId(1), 10 * iteration + 1),
            MagicCommand::CastSpell { object: spell },
        ) else {
            panic!("Channel did not request payment")
        };
        assert!(matches!(
            engine.submit(
                meta(&engine, PlayerId(1), 10 * iteration + 1),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::auto_pay(),
                }
            ),
            MagicOutcome::Committed(_)
        ));
        for (player, id) in [(PlayerId(1), 2), (PlayerId(2), 3)] {
            assert!(matches!(
                engine.submit(
                    meta(&engine, player, 10 * iteration + id),
                    MagicCommand::PassPriority
                ),
                MagicOutcome::Committed(_)
            ));
        }
    }
    let spell = *engine
        .objects_in(hand)
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mine))
        .expect("Mine in hand");
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 4),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Mine did not request payment")
    };
    let offer = engine
        .project(PlayerId(1))
        .payment
        .expect("projected payment")
        .sources
        .into_iter()
        .find_map(|offer| offer.special_source)
        .expect("Channel mana offer");
    check_staged_channel_payment(&engine, &pack);
    let command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
            special_sources: vec![offer, offer],
            ..crate::PaymentSelection::default()
        }),
    };
    let action = engine
        .semantic_action_for_command(PlayerId(1), &command)
        .expect("semantic payment");
    let crate::SimulationActionKind::Pay(selection) = &action.kind else {
        panic!("whole payment")
    };
    assert_eq!(selection.special_sources.len(), 2);
    assert_eq!(selection.special_sources[0], selection.special_sources[1]);
    let (_, dispatched) = engine
        .semantic_dispatch(&action, ActorId(101), ClientCommandId(5))
        .expect("host dispatch binds effect payment");
    assert_eq!(dispatched, command);
    check_channel_offer_in_player_view(&engine, &pack, selection.special_sources[0]);
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    assert_eq!(
        graph
            .pending_payment
            .as_ref()
            .unwrap()
            .offered_special_sources
            .len(),
        2
    );
    assert!(
        graph
            .effects
            .iter()
            .any(|effect| effect.id == selection.special_sources[0])
    );
    let (root, bindings) = check_payment_offer_integrity(&engine, &graph);
    let original = HypotheticalPosition::new(engine, 161, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 162, bindings);
    let offered = rebuilt.legal_actions(64).expect("root offers");
    assert!(offered.actions.iter().any(|candidate| {
        candidate.kind == crate::SimulationActionKind::PaySpecial(selection.special_sources[0])
    }));
    let completions = rebuilt
        .payment_completions(64, 100_000)
        .expect("independent payment completions");
    assert!(completions.actions.iter().any(|candidate| {
        matches!(
            &candidate.kind,
            crate::SimulationActionKind::Pay(payment)
                if payment.special_sources == selection.special_sources
        )
    }));
    let mut forged = action.clone();
    let crate::SimulationActionKind::Pay(selection) = &mut forged.kind else {
        panic!("whole payment")
    };
    selection.special_sources[0] = crate::SemanticEffectHandle(9_999);
    assert!(matches!(
        rebuilt.fork_after(&forged, 100_000),
        Err(crate::SimulationError::InvalidAction)
    ));
    let SimulationTransition::Complete {
        position: actual, ..
    } = original.fork_after(&action, 100_000).expect("pay live")
    else {
        panic!("live payment exceeded work limit")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt.fork_after(&action, 100_000).expect("pay root")
    else {
        panic!("root payment exceeded work limit")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(PlayerId(1))
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(PlayerId(1))
            .expect("live result")
    );
}

fn check_staged_channel_payment(engine: &MagicEngine, pack: &CardPack) {
    let offer = engine
        .project(PlayerId(1))
        .payment
        .expect("projected payment")
        .sources
        .into_iter()
        .find_map(|offer| offer.special_source)
        .expect("Channel mana offer");
    let mut staged = engine.clone();
    for _ in 0..2 {
        assert!(matches!(
            staged.stage_payment_for_fixture(crate::PaymentPart::Special(offer)),
            MagicOutcome::SuspendedPayment(_)
        ));
    }
    let staged_graph = staged
        .semantic_reference_graph(PlayerId(1))
        .expect("staged graph");
    let staged_effects = &staged_graph
        .pending_payment
        .as_ref()
        .expect("staged payment")
        .selected_special_sources;
    assert_eq!(staged_effects.len(), 2);
    assert_eq!(staged_effects[0], staged_effects[1]);
    let (staged_root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([163; 16]),
        [163; 32],
        pack.clone(),
        &staged_graph,
        &truth(&staged, &staged_graph),
    )
    .expect("independent staged payment root");
    assert_eq!(
        staged_root
            .semantic_reference_graph(PlayerId(1))
            .expect("staged root graph"),
        staged_graph
    );
    let staged_view = projected_view(&staged, PlayerId(1));
    let mut changed_payment = staged_view.view().clone();
    changed_payment.payment.as_mut().unwrap().subject = PlayerId(2);
    assert_eq!(
        crate::PlayerView::from_parts(
            pack,
            staged_view.match_id(),
            staged_view.projection_epoch(),
            changed_payment,
            staged_view.recipient().clone(),
            (
                staged_view.text_recipes().clone(),
                staged_view.trigger_text_recipes().clone(),
            ),
            staged_view.decision_parent(),
        ),
        Err(crate::PlayerViewError::InconsistentFact("decision.control"))
    );
    let mut forged_graph = staged_graph.clone();
    forged_graph
        .pending_payment
        .as_mut()
        .unwrap()
        .selected_special_sources[0] = crate::SemanticEffectHandle(9_999);
    let mut forged_view_graph = staged_view.recipient().graph().clone();
    forged_view_graph
        .pending_payment
        .as_mut()
        .unwrap()
        .selected_special_sources[0] = crate::SemanticEffectHandle(9_999);
    let forged_checkpoint = crate::RecipientCheckpoint::new(
        staged_view.recipient().knowledge().clone(),
        forged_view_graph,
        staged_view.recipient().rights().clone(),
    )
    .expect("structural checkpoint");
    assert_eq!(
        crate::PlayerView::from_parts(
            pack,
            staged_view.match_id(),
            staged_view.projection_epoch(),
            staged_view.view().clone(),
            forged_checkpoint,
            (
                staged_view.text_recipes().clone(),
                staged_view.trigger_text_recipes().clone(),
            ),
            staged_view.decision_parent(),
        ),
        Err(crate::PlayerViewError::InconsistentFact(
            "payment.selected_effect_source"
        ))
    );
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([164; 16]),
            [164; 32],
            pack.clone(),
            &forged_graph,
            &truth(&staged, &staged_graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
}

fn check_channel_offer_in_player_view(
    engine: &MagicEngine,
    pack: &CardPack,
    expected: crate::SemanticEffectHandle,
) {
    let viewer = PlayerId(1);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let player_view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("single player view");
    let special = player_view
        .view()
        .payment
        .as_ref()
        .expect("payment view")
        .sources
        .iter()
        .find(|source| source.effect_handle.is_some())
        .expect("effect mana offer");
    assert_eq!(special.source, None);
    assert_eq!(special.special_source, None);
    assert_eq!(special.effect_handle, Some(expected));
    assert!(
        player_view
            .recipient()
            .graph()
            .effects
            .iter()
            .any(|effect| Some(effect.id) == special.effect_handle)
    );
    assert_changed_decision_rejected(pack, &player_view, "decision.payment.options", |visible| {
        visible
            .payment
            .as_mut()
            .expect("payment")
            .sources
            .iter_mut()
            .find(|source| source.effect_handle.is_some())
            .expect("effect offer")
            .mana_kind = None;
    });
    let mut invalid = player_view.view().clone();
    invalid
        .payment
        .as_mut()
        .unwrap()
        .sources
        .iter_mut()
        .find(|source| source.effect_handle.is_some())
        .unwrap()
        .effect_handle = Some(crate::SemanticEffectHandle(9_999));
    assert_eq!(
        crate::PlayerView::from_parts(
            pack,
            player_view.match_id(),
            player_view.projection_epoch(),
            invalid,
            player_view.recipient().clone(),
            (
                player_view.text_recipes().clone(),
                player_view.trigger_text_recipes().clone(),
            ),
            player_view.decision_parent(),
        ),
        Err(crate::PlayerViewError::InconsistentFact(
            "decision.payment.options"
        ))
    );
}

#[test]
fn pending_upkeep_payment_builds_an_independent_recipient_root() {
    let (mut engine, _, mut driver, _, _) = crate::game::test_support::setup_battlefield_with_pack(
        MatchId([65; 16]),
        crate::game::test_support::oracle_fixture_overlay(PHANTASMAL_CARD),
        &[],
        &[PHANTASMAL, ISLAND, ISLAND],
    );
    driver.finish_turn(&mut engine);
    for _ in 0..2 {
        let holder = engine.priority_holder().expect("upkeep priority");
        let meta = driver.meta(&engine, holder);
        let outcome = driver.submit(
            &mut engine,
            holder,
            MagicCommand::PassPriority,
            "resolve upkeep".to_owned(),
        );
        if engine.pending_payment().is_some() {
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::SuspendedPayment(_) | MagicOutcome::Committed(_)
                ),
                "{outcome:?}"
            );
            break;
        }
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "{outcome:?} {meta:?}"
        );
    }
    let viewer = PlayerId(2);
    assert!(engine.pending_payment().is_some());
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let payment = graph.pending_payment.as_ref().expect("ability payment");
    assert_eq!(payment.offered_sources.len(), 4);
    assert!(!payment.remaining.is_empty());
    let player = projected_view(&engine, viewer);
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.payment.options",
        |visible| {
            visible.payment.as_mut().expect("payment").remaining[0].amount += 1;
        },
    );
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.payment.options",
        |visible| {
            visible.payment.as_mut().expect("payment").sources[0].ability_ordinal += 1;
        },
    );
    let mut forged = graph.clone();
    forged
        .pending_payment
        .as_mut()
        .expect("payment")
        .offered_sources[0]
        .ability_ordinal += 1;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([71; 16]),
            [71; 32],
            engine.card_pack().clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let mut wrong_remaining = graph.clone();
    wrong_remaining
        .pending_payment
        .as_mut()
        .expect("payment")
        .remaining[0] = crate::state::ManaRequirement::Generic(99.into());
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([72; 16]),
            [72; 32],
            engine.card_pack().clone(),
            &wrong_remaining,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let crate::SemanticPendingSubject::ResolutionAbility(handle) = payment.subject else {
        panic!("resolution ability")
    };
    assert!(
        graph
            .stack
            .iter()
            .any(|entry| entry.object == handle && entry.spell.is_none())
    );
    let (root, bindings) = check_payment_offer_integrity(&engine, &graph);
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 65, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 66, bindings);
    let answers = rebuilt.pending_answers(16).expect("root answers");
    assert_eq!(
        answers,
        original.pending_answers(16).expect("original answers")
    );
    let answer = answers
        .choices
        .iter()
        .find(|answer| {
            matches!(
                &answer.kind,
                crate::SemanticDecisionKind::Payment(crate::SemanticPaymentAnswer::Cancel)
            )
        })
        .expect("decline payment");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(answer, 100_000)
        .expect("original decline")
    else {
        panic!("original decline did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(answer, 100_000)
        .expect("root decline")
    else {
        panic!("root decline did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
}

fn departed_upkeep_payment() -> (MagicEngine, crate::game::test_support::Driver) {
    use crate::state::{
        MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest,
    };

    let (mut engine, _, mut driver, _, _) = crate::game::test_support::setup_battlefield_with_pack(
        MatchId([153; 16]),
        crate::game::test_support::oracle_fixture_overlay(PHANTASMAL_CARD),
        &[],
        &[PHANTASMAL, ISLAND],
    );
    driver.finish_turn(&mut engine);
    let phantasmal = engine.pack.id_for_oracle(PHANTASMAL).unwrap();
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(phantasmal))
        .unwrap();
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            source,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(2))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(999),
        actor: ActorId(999),
        player: PlayerId(2),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(
            meta,
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(batch)]
        ),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..2 {
        let holder = engine.priority_holder().expect("upkeep priority");
        let outcome = driver.submit(
            &mut engine,
            holder,
            MagicCommand::PassPriority,
            "resolve upkeep".to_owned(),
        );
        if engine.pending_payment().is_some() {
            assert!(matches!(
                outcome,
                MagicOutcome::SuspendedPayment(_) | MagicOutcome::Committed(_)
            ));
            break;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(
        engine.pending_payment().is_some(),
        "departed upkeep trigger payment"
    );
    (engine, driver)
}

#[test]
fn departed_upkeep_source_keeps_private_cost_queries_unlinked() {
    let (mut engine, mut driver) = departed_upkeep_payment();
    let view = projected_view(&engine, PlayerId(2));
    let graph = view.recipient().graph();
    assert!(graph.resolving.is_none());
    assert!(!graph.snapshots.is_empty());
    assert!(graph.stack.iter().any(|entry| matches!(
        entry.references.source,
        Some(crate::SemanticObjectReference::Snapshot(_))
    )));
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
    )
    .unwrap();
    assert!(
        facts
            .library(PlayerId(1))
            .unwrap()
            .complete_order()
            .is_none()
    );
    let (cost_root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([154; 16]),
        [154; 32],
        engine.pack.clone(),
        graph,
        &facts,
    )
    .expect("private resolving payment root");
    let position = crate::game::analysis::PaymentPosition::new(cost_root, 0, bindings);
    crate::game::analysis::recipient_preview_projection::PreviewProjection::new(view.view())
        .observe(&position)
        .expect("issued payment bindings");
    let report = crate::game::analysis::recipient_payment::plan_position_with(
        &position,
        crate::PaymentPlanningLimits {
            outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
        |_, _, _| {},
    )
    .expect("private upkeep cost quote");
    let plan = report.plan.expect("upkeep cost remains payable");
    assert!(plan.opportunities.is_none());
    let pending = engine.pending_payment().unwrap();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
        "commit upkeep payment".to_owned(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        plan.life_after,
        engine.player(PlayerId(2)).unwrap().life.get()
    );
}

#[test]
fn pending_activation_payment_builds_an_independent_recipient_root() {
    let pack = CardPack::from_artifact(PACK).expect("pack");
    let atog = pack.id_for_oracle(ATOG).expect("Atog");
    let thopter = pack.id_for_oracle(THOPTER).expect("Thopter");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([67; 16]),
        [67; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [
                (atog, PlayerId(1)),
                (thopter, PlayerId(1)),
                (thopter, PlayerId(1)),
                (forest, PlayerId(2)),
            ]
            .into_iter()
            .map(|(definition, owner)| crate::PuzzleCard {
                definition,
                owner,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
        },
    )
    .expect("engine");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(atog))
        .expect("Atog source");
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(
        meta,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let payment = graph.pending_payment.as_ref().expect("activation payment");
    let crate::SemanticPendingSubject::ActivatedAbility {
        source: handle,
        ability_ordinal: 0,
    } = payment.subject
    else {
        panic!("activated ability")
    };
    assert!(graph.battlefield.iter().any(|row| row.handle == handle));
    assert_eq!(payment.offered_sacrifices.len(), 2);
    let mut forged = graph.clone();
    forged
        .pending_payment
        .as_mut()
        .expect("payment")
        .offered_sacrifices[0] = handle;
    assert!(matches!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([69; 16]),
            [69; 32],
            pack.clone(),
            &forged,
            &truth(&engine, &graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let player = projected_view(&engine, viewer);
    assert_changed_decision_rejected(&pack, &player, "decision.payment.options", |visible| {
        visible.payment.as_mut().expect("payment").sacrifices[0].object = handle.0;
    });
    let (root, bindings) = check_payment_offer_integrity(&engine, &graph);
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 67, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 68, bindings);
    let answers = rebuilt.pending_answers(16).expect("root answers");
    assert_eq!(
        answers,
        original.pending_answers(16).expect("original answers")
    );
    let sacrifice = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(thopter))
        .expect("Thopter")
        .handle;
    let answer = crate::SemanticDecisionAnswer {
        player: viewer,
        kind: crate::SemanticDecisionKind::Payment(crate::SemanticPaymentAnswer::Pay(
            crate::SimulationPaymentSelection {
                sacrifices: vec![sacrifice],
                ..crate::SimulationPaymentSelection::default()
            },
        )),
    };
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 100_000)
        .expect("original sacrifice")
    else {
        panic!("original sacrifice did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 100_000)
        .expect("root sacrifice")
    else {
        panic!("root sacrifice did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("root result"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result")
    );
    assert!(actual.engine.pending_payment().is_none());
}

/// Offers are sets; selected sources and floating-pool indices retain their order.
/// Exercise all offer collections at the production root boundary, then return
/// the permuted root so the caller also proves its payment continuation.
fn check_payment_offer_integrity(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> (MagicEngine, BTreeMap<AnalysisHandle, ObjectId>) {
    check_corrupt_offers(engine, graph, |payment| &mut payment.offered_sources);
    check_corrupt_offers(engine, graph, |payment| {
        &mut payment.offered_special_sources
    });
    check_corrupt_offers(engine, graph, |payment| &mut payment.offered_sacrifices);
    for corruption in 0..3 {
        let mut forged = graph.clone();
        let payment = forged.pending_payment.as_mut().expect("payment");
        match corruption {
            0 => {
                let Some(offer) = payment.offered_sources.first_mut() else {
                    continue;
                };
                offer.mana_kind = Some(crate::state::ManaKind::Colorless);
            }
            1 => {
                let Some(offer) = payment.offered_special_sources.first_mut() else {
                    continue;
                };
                offer.mana_kind = crate::state::ManaKind::Blue;
            }
            2 => {
                let Some(offer) = payment.offered_special_sources.first_mut() else {
                    continue;
                };
                offer.effect = crate::SemanticEffectHandle(9_999);
            }
            _ => unreachable!(),
        }
        assert!(
            matches!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([74; 16]),
                    [74; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &truth(engine, graph),
                ),
                Err(crate::SimulationError::InvalidObservation)
            ),
            "forged offer was accepted (mutation {corruption})"
        );
    }
    let mut reordered = graph.clone();
    let payment = reordered.pending_payment.as_mut().expect("payment");
    payment.offered_sources.reverse();
    payment.offered_special_sources.reverse();
    payment.offered_sacrifices.reverse();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([70; 16]),
        [70; 32],
        engine.card_pack().clone(),
        &reordered,
        &truth(engine, graph),
    )
    .expect("permuted offers build an independent root");
    let mut actual = root
        .semantic_reference_graph(graph.viewer)
        .expect("root graph");
    let mut expected = graph.clone();
    for graph in [&mut actual, &mut expected] {
        let payment = graph.pending_payment.as_mut().expect("payment");
        payment
            .offered_sources
            .sort_by_key(|offer| (offer.source, offer.ability_ordinal, offer.mana_kind));
        payment
            .offered_special_sources
            .sort_by_key(|offer| (offer.effect, offer.mana_kind));
        payment.offered_sacrifices.sort();
    }
    assert_eq!(actual, expected);
    (root, bindings)
}

fn check_corrupt_offers<T: Clone>(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    offers: fn(&mut crate::SemanticPendingPayment) -> &mut Vec<T>,
) {
    for corruption in 0..3 {
        let mut forged = graph.clone();
        let values = offers(forged.pending_payment.as_mut().expect("payment"));
        if values.is_empty() {
            return;
        }
        match corruption {
            0 => {
                values.pop();
            }
            1 => {
                values.push(values[0].clone());
            }
            2 => {
                if values.len() < 2 {
                    continue;
                }
                values[1] = values[0].clone();
            }
            _ => unreachable!(),
        }
        assert!(
            matches!(
                MagicEngine::from_semantic_graph_with_bindings(
                    MatchId([73; 16]),
                    [73; 32],
                    engine.card_pack().clone(),
                    &forged,
                    &truth(engine, graph),
                ),
                Err(crate::SimulationError::InvalidObservation)
            ),
            "missing or duplicate offer was accepted (mutation {corruption})"
        );
    }
}

#[path = "semantic_root_snow_payment_tests.rs"]
mod snow_payment;
