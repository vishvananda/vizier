//! Live top permissions and anonymous cast occurrences survive independent roots.
use std::collections::BTreeMap;
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PlayerView, SemanticLocation, SemanticReferenceGraph, SemanticRegionHandle,
    SemanticRootHypothesis, ViewerProjection, sample_root_hypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const CAST: &str = include_str!("testdata/library-top-cast-without-look-original.mtg");
const PRINTED_CAST: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-cast-subtype.mtg");
const LOOK: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-look.mtg");
const CONTROL: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/library-top-look-control.mtg");

fn fixture(source: &str) -> MagicEngine {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Korlessa, Scale Singer",
        "Sphinx of Jwar Isle",
        "Dragonborn Looter",
        "Urza's Bauble",
        "Reach Through Mists",
        "Wrath of God",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "library permission root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let built = crate::build_fixture(&input, pack).unwrap();
    input.actions.clear();
    let executed = crate::execute_fixture(built, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert!(executed.report.replay_checked);
    executed.fixture.engine
}

fn truth(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
    let mut result = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..Default::default()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        result.libraries.insert(player, library);
        result.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                hand
            },
        );
    }
    for fact in &graph.rules_history {
        if let vizier_magic::state::HistoryFactKind::Drew {
            player,
            card: None,
            ordinal,
        } = fact.kind
            && player != graph.viewer
            && result.hands[&player].len() == 1
        {
            result
                .drawn_hand_slots
                .entry(player)
                .or_default()
                .insert(ordinal, 0);
        }
    }
    result
}

fn rebuild(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    MagicEngine::from_semantic_graph(
        MatchId([243; 16]),
        [243; 32],
        engine.card_pack().clone(),
        graph,
        hypothesis,
    )
}

fn root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let (observed, projection) = view_with_projection(engine, viewer);
    let graph = observed.recipient().graph();
    let decoded =
        decode_reference_graph(&encode_reference_graph(graph).unwrap(), engine.card_pack())
            .unwrap();
    assert_eq!(&decoded, graph);
    let hypothesis = root_hypothesis(engine, &observed, &projection);
    let root = rebuild(engine, &decoded, &hypothesis).expect("independent library permission root");
    assert_eq!(view(&root, viewer).recipient().graph(), graph);
    root
}

fn root_hypothesis(
    engine: &MagicEngine,
    observed: &PlayerView,
    projection: &ViewerProjection,
) -> SemanticRootHypothesis {
    let mut hypothesis = truth(engine, observed.recipient().graph());
    // Supply explicit offline witnesses for card incarnations that changed
    // zones; they remain outside the exported recipient graph.
    let successors = engine
        .recipient_audit_successors(projection, observed)
        .unwrap();
    hypothesis.opaque_cards = successors.opaque_cards;
    hypothesis.successors = successors.successors;
    hypothesis.successor_chains = successors.successor_chains;
    hypothesis.indirect_successors = successors.indirect_successors;
    hypothesis.hidden_successors = successors.hidden_successors;
    hypothesis.retired_successors = successors.retired_successors;
    hypothesis
}

fn view_with_projection(engine: &MagicEngine, viewer: PlayerId) -> (PlayerView, ViewerProjection) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let observed = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    (observed, projection)
}

fn view(engine: &MagicEngine, viewer: PlayerId) -> PlayerView {
    view_with_projection(engine, viewer).0
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: MagicCommand,
    next: u64,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine.pending_command_id().unwrap_or(ClientCommandId(next)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let mut restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    let result = engine.submit(meta, command.clone());
    assert_eq!(restored.submit(meta, command), result);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    result
}

fn commit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand, next: u64) {
    let result = submit(engine, player, command, next);
    let result = if let MagicOutcome::SuspendedPayment(pending) = result {
        submit(
            engine,
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: vizier_magic::ManaPaymentChoice::auto_pay(),
            },
            next + 100,
        )
    } else {
        result
    };
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn object(
    engine: &MagicEngine,
    owner: PlayerId,
    kind: ZoneKind,
    top: bool,
) -> vizier_core::ObjectId {
    let flow = engine.state().active_flow_context().unwrap();
    let objects = flow
        .objects_in(
            flow.location(kind, (kind != ZoneKind::Battlefield).then_some(owner))
                .unwrap(),
        )
        .unwrap();
    if top {
        *objects.last().unwrap()
    } else {
        objects[0]
    }
}

fn pass(engine: &mut MagicEngine, next: u64) {
    let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
    commit(engine, holder, MagicCommand::PassPriority, next);
}

fn parity(native: &MagicEngine, root: &MagicEngine) {
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            root.semantic_reference_graph(player).unwrap(),
            native.semantic_reference_graph(player).unwrap()
        );
        view(root, player);
    }
}

#[test]
fn keruga_counted_entry_draw_resolves_from_each_recipient_root() {
    for (source, count) in [
        (
            include_str!("../../../compliance/cases/foundation/companion/keruga-entry-count.mtg"),
            3,
        ),
        (
            include_str!("../../../compliance/cases/foundation/companion/keruga-entry-none.mtg"),
            0,
        ),
    ] {
        let compiler = crate::CasePackCompiler::new().unwrap();
        let parsed = crate::parse_input(source, "Keruga entry root").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        // Building the starting state uses the first action to discover the
        // actor but does not execute it. Submit the cast directly below.
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut trigger = crate::build_fixture(&input, pack).unwrap().engine;
        let controller = PlayerId(1);
        let opponent = PlayerId(2);
        let subject = object(&trigger, controller, ZoneKind::Hand, false);
        commit(
            &mut trigger,
            controller,
            MagicCommand::CastSpell { object: subject },
            30,
        );
        pass(&mut trigger, 32);
        pass(&mut trigger, 33);
        let pending = view(&trigger, controller);
        assert_eq!(pending.recipient().graph().stack.len(), 1);
        assert!(pending.recipient().graph().recipient_hand.is_empty());

        let mut native = trigger.clone();
        pass(&mut native, 34);
        pass(&mut native, 35);
        for viewer in [controller, opponent] {
            let mut rebuilt = root(&trigger, viewer);
            pass(&mut rebuilt, 34);
            pass(&mut rebuilt, 35);
            parity(&native, &rebuilt);
            let (library, hand) = rebuilt.hidden_zone_cards(controller);
            assert_eq!((library.len(), hand.len()), (4 - count, count));
            let own = view(&rebuilt, controller);
            let other = view(&rebuilt, opponent);
            assert!(own.recipient().graph().stack.is_empty());
            assert_eq!(own.recipient().graph().recipient_hand.len(), count);
            assert!(other.recipient().graph().visible_other_hands.is_empty());
        }
    }
}

#[test]
fn foreign_library_search_only_exposes_candidates_to_the_chooser() {
    let source = include_str!(
        "../../../compliance/cases/foundation/library-movement/spell-search-opponents-library.mtg"
    );
    let compiler = crate::CasePackCompiler::new().unwrap();
    let parsed = crate::parse_input(source, "foreign library search").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("Bribery cast");
    };
    cast.hold = true;
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let mut engine = crate::execute_fixture(fixture, &input)
        .unwrap()
        .fixture
        .engine;

    let chooser = PlayerId(1);
    let owner = PlayerId(2);
    let priority = engine.project(chooser).priority.holder.unwrap();
    let _ = submit(&mut engine, priority, MagicCommand::PassPriority, 20);
    let priority = engine.project(chooser).priority.holder.unwrap();
    let outcome = submit(&mut engine, priority, MagicCommand::PassPriority, 21);
    assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    let (deciding, projection) = view_with_projection(&engine, chooser);
    let visiting = deciding.recipient().graph();
    let choice = visiting.pending_object_group.as_ref().unwrap();
    assert_eq!(choice.decision_player, chooser);
    assert_eq!(choice.candidates.len(), 2);
    assert_eq!(choice.inspected.len(), 2);
    assert!(choice.inspected.iter().all(|card| card.owner == owner));
    let decoded = decode_reference_graph(
        &encode_reference_graph(visiting).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(&decoded, visiting);
    // The unordered inspected cards must retain their issued labels in the root.
    let hypothesis = root_hypothesis(&engine, &deciding, &projection);
    let root = HypotheticalPosition::from_recipient_graph(
        engine.card_pack().clone(),
        &decoded,
        &hypothesis,
        [243; 32],
    )
    .unwrap();
    assert_eq!(&root.recipient_graph(chooser).unwrap(), visiting);

    let waiting = view(&engine, owner);
    let waiting = waiting.recipient().graph();
    assert!(waiting.pending && waiting.pending_object_group.is_none());
    assert!(waiting.visible_library.is_empty());

    let mut forged = visiting.clone();
    forged.pending_object_group.as_mut().unwrap().inspected[0].owner = chooser;
    assert!(rebuild(&engine, &forged, &truth(&engine, visiting)).is_err());
}

#[test]
fn library_top_roots_preserve_visibility_control_and_cast_once_with_replay() {
    crate::case_foundation_tests::pending_solve_and_solved_roots_round_trip_for_both_recipients();
    crate::case_foundation_tests::library_back_land_roots_preserve_both_selected_faces();
    crate::player_view_library_reveal_tests::live_reveal_tracks_control_phasing_and_multiple_sources();
    for source in [LOOK, CONTROL, CAST, PRINTED_CAST] {
        let engine = fixture(source);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let looking = source != CAST && viewer == PlayerId(1);
            assert_eq!(graph.visible_library.len(), usize::from(looking));
            assert_eq!(
                graph.library_top_look,
                if looking { vec![PlayerId(1)] } else { vec![] }
            );
            assert_eq!(
                graph.library_cast_sources.len(),
                usize::from(source == CAST && viewer == PlayerId(1)),
            );
            if source == PRINTED_CAST && looking {
                let player_view = engine.project(viewer);
                let library = player_view
                    .zones
                    .iter()
                    .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(viewer))
                    .unwrap();
                assert_eq!(library.cards.len(), 1);
                assert!(player_view.actions.iter().any(|offer| {
                    offer.kind == vizier_magic::VisibleActionKind::CastSpell
                        && offer.source == Some(library.cards[0].handle)
                }));
            }
            assert!(
                engine
                    .recipient_hidden_rights(viewer)
                    .unwrap()
                    .values()
                    .all(|right| right.library_positions.is_empty())
            );
            let mut rebuilt = root(&engine, viewer);
            let mut native = engine.clone();
            if source == CAST || source == PRINTED_CAST {
                for current in [&mut native, &mut rebuilt] {
                    let top = object(current, PlayerId(1), ZoneKind::Library, true);
                    commit(
                        current,
                        PlayerId(1),
                        MagicCommand::CastSpell { object: top },
                        1,
                    );
                    pass(current, 2);
                    pass(current, 3);
                }
                assert_eq!(native.hidden_zone_cards(PlayerId(1)).0.len(), 1);
                assert!(
                    native
                        .semantic_reference_graph(PlayerId(1))
                        .unwrap()
                        .library_cast_sources
                        .is_empty()
                );
            }
            parity(&native, &rebuilt);
        }
    }
}

#[test]
fn library_top_roots_reject_forged_permissions_positions_sources_and_hidden_assignments() {
    crate::player_view_airbend_tests::airbend_spell_exemplars_use_recipient_roots();
    crate::player_view_library_reveal_tests::reveal_does_not_leak_deeper_cards_or_authorize_a_foreign_private_look();
    for source in [LOOK, CAST] {
        let engine = fixture(source);
        let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
        let hypothesis = truth(&engine, &graph);
        let mut forged = graph.clone();
        if source == LOOK {
            forged.library_top_look = vec![PlayerId(2)];
            assert!(
                encode_reference_graph(&forged)
                    .and_then(|bytes| decode_reference_graph(&bytes, engine.card_pack()))
                    .is_err()
            );
            forged = graph.clone();
            forged.visible_library[0].depth = 1;
            assert!(rebuild(&engine, &forged, &hypothesis).is_err());
            forged = graph.clone();
            forged.battlefield[0].permanent.as_mut().unwrap().phased_out = true;
            assert!(
                decode_reference_graph(
                    &encode_reference_graph(&forged).unwrap(),
                    engine.card_pack()
                )
                .is_err()
            );
        } else {
            forged.library_cast_sources[0].owner = PlayerId(2);
            assert!(encode_reference_graph(&forged).is_err());
            forged = graph.clone();
            forged.library_cast_sources[0].front = false;
            assert!(encode_reference_graph(&forged).is_err());
            let mut wrong = hypothesis.clone();
            wrong.libraries.get_mut(&PlayerId(1)).unwrap().swap(0, 1);
            assert!(rebuild(&engine, &graph, &wrong).is_err());
        }
        forged = graph.clone();
        forged.battlefield[0].characteristics.abilities.clear();
        assert!(rebuild(&engine, &forged, &hypothesis).is_err());
    }
}

#[test]
fn blind_library_cast_sampling_conditions_the_top_and_retains_known_positions() {
    crate::player_view_airbend_tests::airbend_permissions_and_near_misses_use_recipient_roots();
    let source = CAST.replace("definitions {", "definitions {\n  card @twin { name = \"Generic Library Twin\"; types = [creature]; subtypes = [dragon]; power = 2; toughness = 3; }")
        .replace("card \"Urza's Bauble\" as $bottom; card @top as $top;", "card \"Urza's Bauble\" as $bottom; card @top as $top; card @twin as $twin;");
    let engine = fixture(&source);
    let observed = view(&engine, PlayerId(1));
    let checkpoint = observed.recipient();
    let graph = checkpoint.graph();
    let truth = truth(&engine, graph);
    let mut decks = BTreeMap::new();
    for player in engine.players() {
        let mut cards = truth.libraries[&player].clone();
        cards.extend(&truth.hands[&player]);
        cards.extend(
            graph
                .battlefield
                .iter()
                .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
                .filter(|row| row.owner == player)
                .map(|row| row.representation.card_definition().unwrap()),
        );
        for scenario in graph
            .scenario_cards
            .iter()
            .filter(|card| card.owner == player)
        {
            let index = cards
                .iter()
                .position(|card| *card == scenario.definition)
                .unwrap();
            cards.remove(index);
        }
        decks.insert(player, cards);
    }
    let mut seen = std::collections::BTreeSet::new();
    for seed in (1..=8).map(|seed| [seed; 32]) {
        let hypothesis = sample_root_hypothesis(
            engine.card_pack(),
            graph,
            checkpoint.knowledge(),
            checkpoint.rights(),
            &decks,
            seed,
        )
        .unwrap();
        let top = hypothesis.libraries[&PlayerId(1)][0];
        assert!(
            ["Generic Library Top", "Generic Library Twin"]
                .into_iter()
                .any(|name| engine.card_pack().id_for_name(name) == Some(top))
        );
        seen.insert(top);
        let root = rebuild(&engine, graph, &hypothesis).unwrap();
        assert_eq!(view(&root, PlayerId(1)).recipient().graph(), graph);
        assert!(graph.visible_library.is_empty());
    }
    assert_eq!(
        seen.len(),
        2,
        "distinct legal hidden top faces share one recipient graph"
    );
}

#[test]
fn live_library_look_roots_follow_draws_and_lose_visibility_when_the_source_leaves() {
    crate::case_foundation_tests::hothouse_uses_recipient_actions_and_rebuilds_its_library_permission();
    crate::player_view_library_reveal_tests::live_reveal_exposes_only_current_controllers_top_and_revokes_with_source();
    let draw = LOOK.replace(
        "state {",
        "state {\n  mana A = { blue: 1 };\n  card oracle \"c81ca8ff-92f3-481e-82f7-0673b6c74ea0\" as $draw { owner = A; zone = hand; }",
    );
    // Sphinx has shroud, so remove it with an untargeted printed effect.
    let removal = LOOK.replace(
        "state {",
        "state {\n  mana A = { white: 2, colorless: 2 };\n  card oracle \"34515b16-c9a4-4f98-8c77-416a7a523407\" as $remove { owner = A; zone = hand; }",
    );
    for (source, removing) in [(&draw, false), (&removal, true)] {
        let engine = fixture(source);
        let top = engine.hidden_zone_cards(PlayerId(1)).0[0];
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut rebuilt = root(&engine, viewer);
            let mut native = engine.clone();
            for current in [&mut native, &mut rebuilt] {
                let source = object(current, PlayerId(1), ZoneKind::Hand, false);
                commit(
                    current,
                    PlayerId(1),
                    MagicCommand::CastSpell { object: source },
                    10,
                );
                pass(current, 12);
                pass(current, 13);
            }
            parity(&native, &rebuilt);
            let observed = view(&rebuilt, PlayerId(1));
            if removing {
                assert!(observed.recipient().graph().library_top_look.is_empty());
                assert!(observed.recipient().graph().visible_library.is_empty());
                assert_eq!(rebuilt.hidden_zone_cards(PlayerId(1)).0[0], top);
            } else {
                let visible = &observed.recipient().graph().visible_library;
                assert_eq!(visible.len(), 1);
                assert_ne!(visible[0].definition, top);
                assert_eq!(visible[0].depth, 0);
            }
            assert!(
                observed
                    .recipient()
                    .rights()
                    .values()
                    .all(|right| right.library_positions.is_empty())
            );
            root(&rebuilt, viewer);
        }
    }
}

struct CostFactsOnly;

impl vizier_magic::RecipientHypothesisSource for CostFactsOnly {
    fn sample_root(
        &self,
        _: &vizier_magic::CardPack,
        _: &SemanticReferenceGraph,
        _: &vizier_magic::recipient::knowledge_batch::RecipientKnowledge,
        _: &BTreeMap<PlayerId, vizier_magic::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<SemanticRootHypothesis, vizier_magic::SimulationError> {
        Err(vizier_magic::SimulationError::UnsupportedProfile)
    }
    fn payment_root(
        &self,
        pack: &vizier_magic::CardPack,
        graph: &SemanticReferenceGraph,
        knowledge: &vizier_magic::recipient::knowledge_batch::RecipientKnowledge,
        rights: &BTreeMap<PlayerId, vizier_magic::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<vizier_magic::RecipientPaymentRoot, vizier_magic::SimulationError> {
        vizier_magic::RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(vizier_magic::RecipientPaymentRoot::Facts)
    }
}

#[test]
fn blind_library_costs_remain_unknown_until_announcement_without_blocking_known_spells() {
    crate::player_view_airbend_tests::airbend_permanent_exemplars_use_recipient_roots();
    crate::player_view_library_reveal_tests::reveal_survives_paid_draw_action_and_payment_root();
    let source = CAST.replace("power = 1; toughness = 2;", "mana_cost = [generic 1]; power = 1; toughness = 2;")
        .replace("definitions {", "definitions {\n  card @known { name = \"Generic Known Spell\"; types = [artifact]; mana_cost = [generic 1]; }")
        .replace("state {", "state {\n  mana A = { blue: 2 };\n  card @known as $known { owner = A; zone = hand; }");
    let mut engine = fixture(&source);
    let observed = view(&engine, PlayerId(1));
    let checkpoint = observed.recipient();
    let graph = checkpoint.graph();
    let blind = graph.library_cast_sources[0].handle;
    let known = graph.recipient_hand[0].handle;
    let limits = vizier_magic::PaymentPlanningLimits {
        outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
        ..Default::default()
    };
    for (handle, unknown) in [(blind, true), (known, false)] {
        let prefix = [vizier_magic::SimulationAction {
            player: PlayerId(1),
            kind: vizier_magic::SimulationActionKind::Cast(handle),
        }];
        let request = checkpoint.search_request(&CostFactsOnly, &prefix, 1, [244; 32]);
        let result = vizier_magic::preview_recipient_payment(engine.card_pack(), &request, limits);
        if unknown {
            assert!(matches!(
                result,
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
        } else {
            assert!(result.expect("known spell preview").plan.is_some());
        }
    }
    let top = object(&engine, PlayerId(1), ZoneKind::Library, true);
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: top },
            40
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let announced = view(&engine, PlayerId(1));
    assert!(
        announced
            .recipient()
            .graph()
            .library_cast_sources
            .is_empty()
    );
    assert_eq!(announced.recipient().graph().visible_library.len(), 1);
    assert!(
        announced
            .recipient()
            .rights()
            .values()
            .all(|right| right.library_positions.is_empty())
    );
    let waiting = view(&engine, PlayerId(2));
    assert!(waiting.recipient().graph().visible_library.is_empty());
    assert!(waiting.recipient().graph().library_cast_sources.is_empty());
    root(&engine, PlayerId(1));
    let request = announced
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [245; 32]);
    let report = vizier_magic::plan_recipient_payment(engine.card_pack(), &request, limits)
        .expect("chooser announced cost");
    assert!(report.plan.is_some());
    let pending = engine.pending_payment().unwrap();
    let result = submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: vizier_magic::ManaPaymentChoice::Cancel,
        },
        41,
    );
    assert!(
        matches!(result, MagicOutcome::DecisionAborted),
        "{result:?}"
    );
    let cancelled = view(&engine, PlayerId(1));
    assert!(cancelled.recipient().graph().visible_library.is_empty());
    assert_eq!(cancelled.recipient().graph().library_cast_sources.len(), 1);
    assert!(
        cancelled
            .recipient()
            .rights()
            .values()
            .all(|right| right.library_positions.is_empty())
    );
    root(&engine, PlayerId(1));
}

#[test]
fn printed_dig_up_reveals_only_the_ordinary_selection() {
    use vizier_magic::state::{CardObservation, KnowledgeMask, MagicEventKind};

    let ordinary = include_str!(
        "../../../compliance/cases/foundation/02-casting/cleave-dig-up-printed-basic.mtg"
    );
    assert_eq!(ordinary.matches("mode_group 1 = [mode 1]").count(), 1);
    assert_eq!(ordinary.matches("mana A = { green: 1 };").count(), 1);
    // Both branches find the same Forest. Only the cost and reveal
    // instruction change, so the result cannot be attributed to card type.
    let paid = ordinary
        .replace("mode_group 1 = [mode 1]", "mode_group 1 = [mode 2]")
        .replace(
            "mana A = { green: 1 };",
            "mana A = { green: 1, black: 2, colorless: 1 };",
        );
    let compiler = crate::CasePackCompiler::new().unwrap();
    for (source, reveals) in [(ordinary, true), (paid.as_str(), false)] {
        let parsed = crate::parse_input(source, "printed Dig Up reveal").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();

        // Build a root at the actual mode's search decision, before the
        // selection or its optional disclosure is sent to either recipient.
        let mut prefix = input.clone();
        prefix.actions.truncate(1);
        let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
            prefix.actions[0].kind.as_mut()
        else {
            panic!("printed Dig Up cast");
        };
        cast.hold = true;
        let fixture = crate::build_fixture(&prefix, pack.clone()).unwrap();
        let chooser = fixture.players["A"];
        let waiting = fixture.players["B"];
        let mut engine = crate::execute_fixture(fixture, &prefix)
            .unwrap()
            .fixture
            .engine;
        let active = engine.project(chooser).priority.holder.unwrap();
        let first = submit(&mut engine, active, MagicCommand::PassPriority, 80);
        assert!(matches!(first, MagicOutcome::Committed(_)), "{first:?}");
        let active = engine.project(chooser).priority.holder.unwrap();
        let next = submit(&mut engine, active, MagicCommand::PassPriority, 81);
        assert!(
            matches!(next, MagicOutcome::SuspendedObjectGroup(_)),
            "{next:?}"
        );
        let private_view = view(&engine, chooser);
        let graph = private_view.recipient().graph();
        let decision = graph.pending_object_group.as_ref().unwrap();
        assert_eq!(decision.decision_player, chooser);
        let mut found = decision
            .inspected
            .iter()
            .filter(|card| decision.candidates.contains(&card.handle))
            .map(|card| card.definition)
            .collect::<Vec<_>>();
        let basics = [
            "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6", // Forest
            "b2c6aa39-2d2a-459c-a555-fb48ba993373", // Island
        ];
        let other = [
            "38a12bd7-4394-44a8-91a0-6a4ff7fa4f71", // nonbasic land
            "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24", // nonland
        ];
        let expected_ids: &[_] = if reveals { &[] } else { &other };
        let mut expected = basics
            .iter()
            .chain(expected_ids)
            .map(|oracle_id| pack.id_for_oracle(oracle_id).unwrap())
            .collect::<Vec<_>>();
        found.sort_unstable();
        expected.sort_unstable();
        assert_eq!(decision.candidates.len(), expected.len());
        assert_eq!(found, expected);
        let waiting_view = view(&engine, waiting);
        let graph = waiting_view.recipient().graph();
        assert!(graph.pending && graph.pending_object_group.is_none());
        assert!(graph.visible_library.is_empty());
        let _ = root(&engine, chooser);

        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let selected = fixture.objects["forest"];
            let owner = fixture.players["A"];
            let opponent = fixture.players["B"];
            let done = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(done.report.category, crate::CaseCategory::Legal, "{path:?}");
            assert!(done.report.replay_checked, "{path:?}");
            let mut owner_reveals = 0;
            // Moving into the hand gives the card a new identity (rule
            // 400.7). Only the printed reveal carries knowledge forward.
            let in_hand = object(&done.fixture.engine, owner, ZoneKind::Hand, true);
            assert_ne!(in_hand, selected);
            let mut opponent_disclosures = Vec::new();
            for event in done
                .fixture
                .engine
                .batches()
                .iter()
                .flat_map(|batch| &batch.events)
            {
                if let MagicEventKind::ObjectKnowledgeGranted {
                    viewer,
                    grants,
                    observation,
                    ..
                } = &event.kind
                {
                    // The reveal observation belongs only to the player whose
                    // library was searched. Each recipient gets a distinct
                    // knowledge grant, including the opponent if it was public.
                    if *observation == Some(CardObservation::Revealed) {
                        assert_eq!(*viewer, owner, "{path:?}");
                        assert_eq!(grants.len(), 1, "{path:?}");
                        assert_eq!(grants[0].object, selected, "{path:?}");
                        owner_reveals += 1;
                    }
                    if *viewer == opponent {
                        assert_eq!(grants.len(), 1, "{path:?}");
                        let grant = &grants[0];
                        assert!(grant.facts.contains(KnowledgeMask::DEFINITION));
                        if grant.object == in_hand {
                            assert!(!grant.facts.contains(KnowledgeMask::POSITION));
                            assert!(!grant.facts.contains(KnowledgeMask::ORDER));
                        }
                        assert_eq!(*observation, None, "{path:?}");
                        assert_eq!(
                            event.visibility,
                            vizier_magic::state::VisibilityScope::Players(vec![opponent]),
                            "{path:?}",
                        );
                        opponent_disclosures.push(grant.object);
                    }
                }
            }
            assert_eq!(owner_reveals, usize::from(reveals), "{path:?}");
            if reveals {
                assert_eq!(opponent_disclosures, [selected, in_hand], "{path:?}");
            } else {
                assert!(opponent_disclosures.is_empty(), "{path:?}");
            }
        }
    }
}
