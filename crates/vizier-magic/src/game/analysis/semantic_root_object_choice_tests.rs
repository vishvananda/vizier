//! Resolution object choices bind candidate identities to the recipient root.
use super::*;

const COPY: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009904","name":"Generic Artifact Copy","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."}"#;
const DEMON: &str = "00000000-0000-4000-8000-000000000249";
const RELIC: &str = "00000000-0000-4000-8000-000000000250";
const DEMON_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Any Artifact Demon","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Creature — Phyrexian Demon","oracle_text":"Flying\nFirst strike\nAt the beginning of your upkeep, you may sacrifice an artifact. If you don't, tap this creature and it deals 2 damage to you.","power":"6","toughness":"6","keywords":["Flying","First strike"]}"#;
const RELIC_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000250","name":"Any Relic","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"1","toughness":"1"}"#;
const LAND_TAX: &str = "00000000-0000-4000-8000-000000000301";
const LAND_TAX_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000301","name":"Land Tax","layout":"normal","mana_cost":"{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, if an opponent controls more lands than you, you may search your library for up to three basic land cards, reveal them, put them into your hand, then shuffle.","colors":["W"],"keywords":[],"produced_mana":null}"#;
const JESTERS_CAP: &str = "8783a94a-d0b2-4291-a550-dbcf8e16bf4b";
const TOP_THREE_SELECTION_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009921","name":"Test Selection","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#;

/// Copies of one card in a searched library are one answer.
fn assert_one_answer_a_card(
    choices: &[crate::SemanticDecisionAnswer],
    choice: &crate::SemanticPendingObjectChoice,
    cards: &std::collections::BTreeSet<vizier_content_magic::CardDefId>,
) {
    let answered = choices
        .iter()
        .map(|answer| match &answer.kind {
            crate::SemanticDecisionKind::Object(handle) => {
                assert!(choice.candidates.contains(handle));
                choice
                    .inspected
                    .iter()
                    .find(|card| card.handle == *handle)
                    .expect("an inspected card")
                    .definition
            }
            crate::SemanticDecisionKind::Boolean(_)
            | crate::SemanticDecisionKind::Scalar(_)
            | crate::SemanticDecisionKind::Component(_)
            | crate::SemanticDecisionKind::TriggerOrder(_)
            | crate::SemanticDecisionKind::ManaAbility(_)
            | crate::SemanticDecisionKind::TappedState { .. }
            | crate::SemanticDecisionKind::BasicLandType(_)
            | crate::SemanticDecisionKind::TextWord { .. }
            | crate::SemanticDecisionKind::CancelTappedState
            | crate::SemanticDecisionKind::CancelBasicLandType
            | crate::SemanticDecisionKind::CancelTextWord
            | crate::SemanticDecisionKind::Replacement(_)
            | crate::SemanticDecisionKind::DeathReplacement(_)
            | crate::SemanticDecisionKind::DeclineReplacement
            | crate::SemanticDecisionKind::CancelObject
            | crate::SemanticDecisionKind::Objects { .. }
            | crate::SemanticDecisionKind::Proliferate { .. }
            | crate::SemanticDecisionKind::DiscardPlacement(_)
            | crate::SemanticDecisionKind::CancelObjects(_)
            | crate::SemanticDecisionKind::Variables(_)
            | crate::SemanticDecisionKind::Modes(_)
            | crate::SemanticDecisionKind::Targets(_)
            | crate::SemanticDecisionKind::CancelVariables
            | crate::SemanticDecisionKind::CancelModes
            | crate::SemanticDecisionKind::CancelTargets
            | crate::SemanticDecisionKind::Payment(_) => panic!("unexpected library answer"),
        })
        .collect::<Vec<_>>();
    assert_eq!(answered.len(), cards.len());
    assert_eq!(
        answered
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>(),
        *cards
    );
}

fn assert_no_payment_preparation(pack: &CardPack, view: &crate::PlayerView) {
    let decks = std::collections::BTreeMap::<PlayerId, Vec<vizier_content_magic::CardDefId>>::new();
    let request = view.recipient().search_request(&decks, &[], 1, [23; 32]);
    let prepared = crate::prepare_recipient_interactions(
        pack,
        &request,
        view.view(),
        crate::PaymentPlanningLimits::default(),
    )
    .expect("no payment offer needs no cost root");
    assert!(prepared.payments.is_empty());
    assert!(prepared.mana.is_empty());
}

#[test]
fn opponent_library_inspection_builds_a_private_recipient_root() {
    use crate::{AbilityActivation, ManaPaymentChoice, PuzzleCard, PuzzleSetup};

    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let bears = pack.id_for_oracle(BEARS).expect("Bears");
    let cap = pack.id_for_oracle(JESTERS_CAP).expect("Jester's Cap");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(cap, PlayerId(1), ZoneKind::Battlefield)];
    cards.extend((0..2).map(|_| card(forest, PlayerId(1), ZoneKind::Battlefield)));
    cards.extend((0..10).map(|_| card(forest, PlayerId(1), ZoneKind::Library)));
    cards.extend((0..4).map(|_| card(forest, PlayerId(2), ZoneKind::Library)));
    cards.extend((0..3).map(|_| card(mountain, PlayerId(2), ZoneKind::Library)));
    cards.extend((0..3).map(|_| card(bears, PlayerId(2), ZoneKind::Library)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([221; 16]),
        [222; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("Jester's Cap puzzle");
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(cap))
        .expect("Cap on battlefield");
    let submit = |engine: &mut MagicEngine, player: PlayerId, id, command| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    let MagicOutcome::Suspended(target) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("Cap activation should ask for a target");
    };
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        target
            .choose_single(Target::Player(PlayerId(2)))
            .expect("target"),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let payment = engine.pending_payment().expect("payment");
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );

    let viewer = PlayerId(1);
    let view = projected_view(&engine, viewer);
    assert_no_payment_preparation(&pack, &view);
    let graph = view.recipient().graph();
    let choice = graph.pending_object_choice.as_ref().expect("search choice");
    assert_eq!(choice.inspected.len(), 10);
    assert!(
        choice
            .inspected
            .iter()
            .all(|card| card.owner == PlayerId(2))
    );
    let other = projected_view(&engine, PlayerId(2));
    assert!(other.recipient().graph().pending);
    assert!(other.recipient().graph().pending_object_choice.is_none());
    assert!(
        other
            .view()
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .is_some_and(|zone| zone.cards.is_empty())
    );

    let constraints = crate::recipient_card_constraints(
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
    )
    .expect("recipient constraints");
    assert_eq!(
        constraints.library[&PlayerId(2)],
        BTreeMap::from([(forest, 4), (mountain, 3), (bears, 3)])
    );
    inspected_facts_survive_withdrawal_allowances(&view);
    let decks = BTreeMap::from([
        (
            PlayerId(1),
            std::iter::once(cap)
                .chain(std::iter::repeat_n(forest, 12))
                .collect(),
        ),
        (
            PlayerId(2),
            std::iter::repeat_n(forest, 4)
                .chain(std::iter::repeat_n(mountain, 3))
                .chain(std::iter::repeat_n(bears, 3))
                .collect(),
        ),
    ]);
    let hypothesis = crate::sample_root_hypothesis(
        &pack,
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
        &decks,
        [225; 32],
    )
    .expect("inspected-library hypothesis");

    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([223; 16]),
        [224; 32],
        pack,
        graph,
        &hypothesis,
    )
    .expect("independent root");
    let (context, _) =
        crate::game::analysis::simulation_actions::Context::semantic_seed(&root, &bindings, viewer)
            .expect("bound root context");
    assert_eq!(
        super::super::export(&root, &context).expect("bound root graph"),
        *graph
    );
    let rebuilt = HypotheticalPosition::new(root, 223, bindings);
    let answers = rebuilt.pending_answers(64).expect("root answers");
    assert_one_answer_a_card(
        &answers.choices,
        choice,
        &std::collections::BTreeSet::from([forest, mountain, bears]),
    );
    let first = answers.choices.first().expect("a library card");
    let SimulationTransition::Complete { position, .. } = rebuilt
        .fork_after_answer(first, 100_000)
        .expect("first selection")
    else {
        panic!("first selection did not complete")
    };
    assert_eq!(
        position
            .engine
            .semantic_reference_graph(viewer)
            .expect("partially selected root")
            .pending_object_choice
            .as_ref()
            .map(|choice| choice.chosen.len()),
        Some(1)
    );
}

fn inspected_facts_survive_withdrawal_allowances(view: &crate::PlayerView) {
    use crate::recipient::knowledge::ZoneKnowledge;
    use crate::recipient::knowledge_batch::RecipientKnowledge;
    let current = view.recipient();
    let zones = current
        .knowledge()
        .zones()
        .map(|(player, library, hand, _)| {
            let mut record = library.record().clone();
            // Simulate memory that contains unassigned prior departures. Current
            // inspection must not spend that budget to forget a visible identity.
            record.withdrawn = 10;
            (
                player,
                ZoneKnowledge::restore(record).unwrap(),
                hand.clone(),
            )
        });
    let memory = RecipientKnowledge::from_zones(
        *current.knowledge().cursor(),
        current.knowledge().memory(),
        zones,
    );
    let actual =
        crate::recipient_card_constraints(current.graph(), &memory, current.rights()).unwrap();
    let expected =
        crate::recipient_card_constraints(current.graph(), current.knowledge(), current.rights())
            .unwrap();
    assert_eq!(actual, expected);
}

fn assert_inspected_cost_root(engine: &MagicEngine, player: &crate::PlayerView, viewer: PlayerId) {
    let issued = player.recipient();
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        issued.graph(),
        issued.knowledge(),
        issued.rights(),
    )
    .expect("inspected cost facts");
    let (cost_root, cost_bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([88; 16]),
        [88; 32],
        engine.card_pack().clone(),
        issued.graph(),
        &facts,
    )
    .expect("inspected cost root");
    for card in &issued
        .graph()
        .pending_object_choice
        .as_ref()
        .expect("inspected choice")
        .inspected
    {
        let object = cost_bindings[&card.handle];
        assert_eq!(cost_root.card_definition(object), Some(card.definition));
    }
    let location = cost_root.location(ZoneKind::Library, Some(viewer));
    let context = cost_root.state.active_flow_context().unwrap();
    let domain = cost_root
        .cost_query_regions
        .as_ref()
        .expect("partial order");
    assert_eq!(
        domain.count(cost_root.match_id(), context, location),
        Some(3)
    );
    assert!(
        domain
            .objects(cost_root.match_id(), context, location)
            .expect("inspected membership")
            .into_members()
            .is_none(),
        "inspecting a library does not disclose its order"
    );
    assert!(cost_root.semantic_reference_graph(viewer).is_err());
}

#[test]
fn pending_top_three_inspection_exports_a_private_choice() {
    let pack = crate::game::test_support::oracle_fixture_overlay(TOP_THREE_SELECTION_CARD);
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let selection = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009921")
        .expect("selection");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([89; 16]),
        [89; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![forest, mountain, forest, mountain, selection],
            ),
            (PlayerId(2), vec![forest; 5]),
        ],
        1,
    )
    .expect("match");
    let submit = |engine: &mut MagicEngine, player: PlayerId, id, command| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let MagicOutcome::Suspended(targets) = submit(
        &mut engine,
        PlayerId(1),
        1,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("target prompt");
    };
    let target = targets
        .choose_single(Target::Player(PlayerId(1)))
        .expect("own library");
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 1, target),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let view = try_projected_view_with_projection(&engine, PlayerId(1), &mut projection)
        .expect("chooser player view");
    let issued = view.recipient();
    let choice = issued
        .graph()
        .pending_object_choice
        .as_ref()
        .expect("top-three choice");
    assert_eq!(choice.inspected.len(), 3);
    assert_eq!(choice.ordered_inspection.len(), 3);
    let visible = view
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
        .expect("chooser library");
    assert!(
        visible
            .cards
            .iter()
            .rev()
            .map(|card| card.handle)
            .eq(choice.ordered_inspection.iter().map(|handle| handle.0))
    );
    assert_changed_decision_rejected(
        engine.card_pack(),
        &view,
        "library.inspected_order",
        |view| {
            view.zones
                .iter_mut()
                .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
                .expect("chooser library")
                .cards
                .reverse();
        },
    );
    assert_eq!(
        issued
            .knowledge()
            .library(PlayerId(1))
            .unwrap()
            .record()
            .count,
        4
    );
    assert_no_payment_preparation(engine.card_pack(), &view);
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        issued.graph(),
        issued.knowledge(),
        issued.rights(),
    )
    .expect("payment facts");
    assert!(matches!(
        MagicEngine::from_payment_facts_with_bindings(
            MatchId([90; 16]),
            [90; 32],
            engine.card_pack().clone(),
            issued.graph(),
            &facts,
        ),
        Err(crate::SimulationError::IncompleteKnowledge)
    ));
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_choice.is_none());
    assert!(opponent.recipient().graph().visible_library.is_empty());
    let chosen = choice.candidates[0];
    let original = projection.resolve(chosen.0).expect("issued candidate");
    let action = crate::SimulationAction {
        player: PlayerId(1),
        kind: crate::SimulationActionKind::ChooseObject(chosen),
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(3))
        .expect("dispatch issued choice");
    assert!(matches!(
        &command,
        MagicCommand::ChooseObject { object, .. } if *object == original
    ));
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let next = try_projected_view_with_projection(&engine, PlayerId(1), &mut projection)
        .expect("next chooser player view");
    let next_choice = next
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()
        .expect("remaining reorder choice");
    assert_eq!(next_choice.chosen, vec![chosen]);
    assert_eq!(next_choice.ordered_inspection, choice.ordered_inspection);
}

#[test]
fn pending_library_search_builds_an_independent_recipient_root() {
    use crate::game::test_support::{CARDS, move_to_zone, setup_battlefield};
    use crate::state::ObjectRole;

    let cards = format!("{CARDS}\n{LAND_TAX_CARD}");
    let (mut engine, _, mut driver, _, _) = setup_battlefield(
        MatchId([85; 16]),
        &cards,
        &[LAND_TAX, FOREST],
        &[FOREST, FOREST],
    );
    let forest = engine.pack.id_for_oracle(FOREST).expect("Forest");
    let forests = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.controller(*object) == Some(PlayerId(1))
                && engine.card_definition(*object) == Some(forest)
        })
        .collect::<Vec<_>>();
    for (sequence, forest) in [1, 2].into_iter().zip(forests.into_iter().take(2)) {
        move_to_zone(
            &mut engine,
            forest,
            ZoneKind::Library,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            sequence,
        );
    }
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::PassPriority,
        "resolve Land Tax trigger".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(optional) = outcome else {
        panic!("Land Tax search offer: {outcome:?}");
    };
    let viewer = PlayerId(1);
    let offered = projected_view(&engine, viewer);
    assert!(
        offered
            .recipient()
            .graph()
            .pending_object_choice
            .as_ref()
            .expect("optional search choice")
            .inspected
            .is_empty()
    );
    let outcome = driver.submit(
        &mut engine,
        viewer,
        optional.choose(optional.source).expect("accept the search"),
        "accept Land Tax search".to_owned(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph
        .pending_object_choice
        .as_ref()
        .expect("library choice");
    assert_eq!(choice.inspected.len(), 3);
    let player = projected_view(&engine, viewer);
    assert_inspected_cost_root(&engine, &player, viewer);
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "decision.object_choice.options",
        |view| {
            view.object_choice
                .as_mut()
                .expect("library choice")
                .candidates
                .reverse();
        },
    );
    let view_inspected = &player
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()
        .expect("view library choice")
        .inspected;
    assert_eq!(view_inspected.len(), 3);
    let inspected = view_inspected[0].handle.0;
    assert_changed_decision_rejected(
        engine.card_pack(),
        &player,
        "library.inspected_card",
        |view| {
            let card = view
                .zones
                .iter_mut()
                .flat_map(|zone| &mut zone.cards)
                .find(|card| card.handle == inspected)
                .expect("inspected library card");
            card.owner = PlayerId(2);
        },
    );
    assert_changed_decision_rejected(engine.card_pack(), &player, "library.identity", |view| {
        let card = view
            .zones
            .iter_mut()
            .flat_map(|zone| &mut zone.cards)
            .find(|card| card.handle == inspected)
            .expect("inspected library card");
        card.handle = view_inspected[1].handle.0;
    });
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([86; 16]),
        [86; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 85, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 86, bindings);
    let answers = original.pending_answers(8).expect("answers");
    assert_eq!(rebuilt.pending_answers(8).expect("root answers"), answers);
    let answer = answers
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Object(_)))
        .expect("land choice");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original land answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root land answer did not complete")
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
    let second_graph = actual
        .engine
        .semantic_reference_graph(viewer)
        .expect("partially selected graph");
    let second_choice = second_graph
        .pending_object_choice
        .as_ref()
        .expect("second choice");
    assert_eq!(
        (second_choice.candidates.len(), second_choice.chosen.len()),
        (2, 1)
    );
    let (second_root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([87; 16]),
        [87; 32],
        actual.engine.pack.clone(),
        &second_graph,
        &truth(&actual.engine, &second_graph),
    )
    .expect("partially selected root");
    assert_eq!(
        second_root
            .semantic_reference_graph(viewer)
            .expect("second root graph"),
        second_graph
    );
}

#[test]
fn pending_trigger_sacrifice_builds_an_independent_recipient_root() {
    let (mut engine, _, mut driver, _, _) = crate::game::test_support::setup_battlefield_with_pack(
        MatchId([83; 16]),
        crate::game::test_support::oracle_fixture_overlay(&format!("{DEMON_CARD}\n{RELIC_CARD}")),
        &[],
        &[DEMON, RELIC],
    );
    driver.finish_turn(&mut engine);
    let viewer = PlayerId(2);
    let holder = engine.priority_holder().expect("first priority");
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let holder = engine.priority_holder().expect("second priority");
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve optional sacrifice trigger".to_owned(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_object_choice.as_ref().expect("object choice");
    assert!(matches!(
        choice.subject,
        crate::SemanticPendingSubject::ResolutionAbility(_)
    ));
    assert_eq!(choice.candidates.len(), 1);
    let opponent = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_object_choice.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([84; 16]),
        [84; 32],
        engine.pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 83, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 84, bindings);
    let answers = original.pending_answers(8).expect("answers");
    assert_eq!(rebuilt.pending_answers(8).expect("root answers"), answers);
    let answer = answers
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Object(_)))
        .expect("artifact choice");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original artifact answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root artifact answer did not complete")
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

#[test]
fn triggered_sacrifice_rebinds_an_unordered_candidate_domain() {
    let (mut engine, _, mut driver, _, _) = crate::game::test_support::setup_battlefield_with_pack(
        MatchId([204; 16]),
        crate::game::test_support::oracle_fixture_overlay(&format!("{DEMON_CARD}\n{RELIC_CARD}")),
        &[],
        &[DEMON, RELIC, RELIC],
    );
    driver.finish_turn(&mut engine);
    let holder = engine.priority_holder().unwrap();
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let holder = engine.priority_holder().unwrap();
    assert!(matches!(
        driver.submit(
            &mut engine,
            holder,
            MagicCommand::PassPriority,
            String::new()
        ),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let cursor = engine.in_flight.as_mut().unwrap();
    let crate::game::in_flight::InFlightStage::ObjectChoice { candidates, .. } = &mut cursor.stage
    else {
        panic!("sacrifice choice")
    };
    assert_eq!(candidates.len(), 2);
    candidates.reverse();
    cursor.refresh_hash();
    engine
        .validate_in_flight()
        .expect("same unordered native choice");
    let viewer = PlayerId(2);
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let hypothesis = truth(&engine, &graph);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([205; 16]),
        [205; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("rebound sacrifice root");
    let original = HypotheticalPosition::new(engine, 204, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 205, bindings);
    let answers = original.pending_answers(16).unwrap();
    assert!(answers.complete && answers.choices.len() > 1);
    assert_eq!(rebuilt.pending_answers(16).unwrap(), answers);
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("native sacrifice")
        };
        let SimulationTransition::Complete {
            position: rebound, ..
        } = rebuilt.fork_after_answer(&answer, 100_000).unwrap()
        else {
            panic!("rebound sacrifice")
        };
        assert_eq!(
            actual.engine.semantic_reference_graph(viewer).unwrap(),
            rebound.engine.semantic_reference_graph(viewer).unwrap()
        );
    }
    for duplicate in [false, true] {
        let mut invalid = graph.clone();
        let candidates = &mut invalid.pending_object_choice.as_mut().unwrap().candidates;
        if duplicate {
            candidates.push(candidates[0]);
        } else {
            candidates.pop();
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([206; 16]),
                [206; 32],
                original.engine.pack.clone(),
                &invalid,
                &hypothesis,
            )
            .is_err()
        );
    }
}

#[test]
fn pending_copy_selection_builds_an_independent_recipient_root() {
    let pearl = UNLIMITED
        .lines()
        .find(|line| line.contains(r#""name":"Mox Pearl""#))
        .expect("Mox Pearl fixture");
    let pack = CardPack::from_json_lines(&format!("{pearl}\n{COPY}")).expect("copy pack");
    let mox = pack.id_for_oracle(MOX_PEARL).expect("Mox Pearl");
    let copy = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009904")
        .expect("copy");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [(mox, ZoneKind::Battlefield), (copy, ZoneKind::Hand)]
                .into_iter()
                .map(|(definition, zone)| crate::PuzzleCard {
                    definition,
                    owner: viewer,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .expect("engine");
    let spell = *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(viewer)))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(copy))
        .expect("copy in hand");
    let submit = |engine: &mut MagicEngine, player: PlayerId, id: u64, command: MagicCommand| {
        engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(100 + u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    };
    let cast = submit(
        &mut engine,
        viewer,
        1,
        MagicCommand::CastSpell { object: spell },
    );
    assert!(matches!(cast, MagicOutcome::Committed(_)), "{cast:?}");
    let pass = submit(&mut engine, viewer, 2, MagicCommand::PassPriority);
    assert!(matches!(pass, MagicOutcome::Committed(_)), "{pass:?}");
    let outcome = submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let choice = graph.pending_object_choice.as_ref().expect("object choice");
    assert!(matches!(
        choice.subject,
        crate::SemanticPendingSubject::ResolutionSpell(_)
    ));
    assert_eq!(choice.candidates.len(), 1);
    assert!(
        graph
            .battlefield
            .iter()
            .any(|row| row.handle == choice.candidates[0])
    );
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent");
    assert!(opponent.pending && opponent.pending_object_choice.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([82; 16]),
        [82; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 81, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 82, bindings);
    let answers = original.pending_answers(8).expect("answers");
    assert_eq!(rebuilt.pending_answers(8).expect("root answers"), answers);
    let answer = answers
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, crate::SemanticDecisionKind::Object(_)))
        .expect("copy target");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original
        .fork_after_answer(&answer, 1024)
        .expect("original answer")
    else {
        panic!("original copy answer did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt
        .fork_after_answer(&answer, 1024)
        .expect("root answer")
    else {
        panic!("root copy answer did not complete")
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
