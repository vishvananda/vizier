//! Rebuild the public Prepared copy and continue it without consulting the host.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PlayerView,
    SemanticLocation, SemanticReferenceGraph, SemanticRegionHandle, SemanticRootHypothesis,
    ViewerProjection,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

const SOURCE: &str = include_str!("testdata/prepared-source-and-cast-original.mtg");
const PRINTED: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/prepared-source-and-cast.mtg");
const CONTROL: &str = include_str!("testdata/prepared-control-change-root.mtg");
const REPEAT: &str = include_str!("testdata/prepared-repeat-root.mtg");

fn fixture(source: &str, count: usize) -> MagicEngine {
    fixture_with_cards(
        source,
        count,
        &["Plains", "Island", "Swamp", "Mountain", "Forest"],
    )
}

fn fixture_with_cards(source: &str, count: usize, names: &[&str]) -> MagicEngine {
    let compiler = crate::CasePackCompiler::for_named_cards(names).unwrap();
    let parsed = crate::parse_input(source, "prepared root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let built = crate::build_fixture(&input, pack).unwrap();
    input.actions.truncate(count);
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
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let decoded =
        decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
            .unwrap();
    assert_eq!(decoded, graph);
    let root =
        rebuild(engine, &decoded, &truth(engine, &graph)).expect("independent Prepared root");
    assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    root
}

fn view(engine: &MagicEngine, viewer: PlayerId) -> PlayerView {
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
    engine
        .player_view(
            &mut ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap()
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

fn objects(engine: &MagicEngine, kind: ZoneKind) -> Vec<vizier_core::ObjectId> {
    let flow = engine.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(kind, None).unwrap())
        .unwrap()
        .to_vec()
}

fn copy_owner(engine: &MagicEngine) -> PlayerId {
    engine
        .semantic_reference_graph(PlayerId(1))
        .unwrap()
        .zones
        .into_iter()
        .flat_map(|zone| zone.cards)
        .find(|row| {
            row.designations
                .iter()
                .any(|tag| tag.kind == vizier_magic::state::PREPARED_SOURCE_DESIGNATION)
        })
        .unwrap()
        .owner
}

fn copy(engine: &MagicEngine) -> vizier_core::ObjectId {
    objects(engine, ZoneKind::Battlefield)
        .iter()
        .find_map(|source| engine.prepared_spell_copy(*source))
        .expect("one linked copy")
}

fn cast_and_resolve(native: &mut MagicEngine, root: &mut MagicEngine) {
    let native_copy = copy(native);
    let root_copy = copy(root);
    commit(
        native,
        PlayerId(1),
        MagicCommand::CastSpell {
            object: native_copy,
        },
        301,
    );
    commit(
        root,
        PlayerId(1),
        MagicCommand::CastSpell { object: root_copy },
        301,
    );
    parity(native, root);
    assert!(objects(native, ZoneKind::Exile).is_empty());
    for next in [302, 303] {
        pass(native, next);
        pass(root, next);
    }
    parity(native, root);
    assert!(objects(native, ZoneKind::Stack).is_empty());
}

#[test]
fn prepared_roots_preserve_link_control_and_cast_with_replay() {
    crate::player_view_suspect_tests::suspect_designation_and_conditional_continuation_rebuild_for_both_recipients();
    let engine = fixture(CONTROL, 2);
    let old_owner = copy_owner(&engine);
    assert_eq!(old_owner, PlayerId(2));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut recipient = root(&engine, viewer);
        assert_eq!(copy_owner(&recipient), old_owner);
        let mut native = engine.clone();
        cast_and_resolve(&mut native, &mut recipient);
    }
}

#[test]
fn prepared_roots_preserve_source_and_repeated_preparation_without_extra_cards() {
    for (source, prefix) in [(SOURCE, 1), (REPEAT, 2), (REPEAT, 4)] {
        let engine = fixture(source, prefix);
        assert_eq!(objects(&engine, ZoneKind::Exile).len(), 1);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let mut recipient = root(&engine, viewer);
            let mut native = engine.clone();
            cast_and_resolve(&mut native, &mut recipient);
        }
    }
}

#[test]
fn prepared_roots_reject_forged_designations_links_and_faces() {
    use vizier_magic::state::{
        CardSubstrate, Duration, PREPARED_DESIGNATION, PREPARED_SOURCE_DESIGNATION, RuleTag,
        TypedValue,
    };
    use vizier_magic::{SemanticCostSource, SemanticObjectReference};
    let engine = fixture(SOURCE, 1);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let hypothesis = truth(&engine, &graph);
        for fault in 0..9 {
            let mut bad = graph.clone();
            match fault {
                0 => {
                    bad.battlefield
                        .iter_mut()
                        .flat_map(|row| &mut row.designations)
                        .find(|tag| tag.kind == PREPARED_DESIGNATION)
                        .unwrap()
                        .value = TypedValue::Bool(false);
                }
                1 => {
                    bad.battlefield
                        .iter_mut()
                        .flat_map(|row| &mut row.designations)
                        .find(|tag| tag.kind == PREPARED_DESIGNATION)
                        .unwrap()
                        .source = SemanticCostSource::Rule(RuleTag(1));
                }
                2 => {
                    bad.battlefield
                        .iter_mut()
                        .flat_map(|row| &mut row.designations)
                        .find(|tag| tag.kind == PREPARED_DESIGNATION)
                        .unwrap()
                        .duration = Duration::Uses(1.into());
                }
                3 => bad
                    .zones
                    .iter_mut()
                    .flat_map(|zone| &mut zone.cards)
                    .find(|row| {
                        row.designations
                            .iter()
                            .any(|tag| tag.kind == PREPARED_SOURCE_DESIGNATION)
                    })
                    .unwrap()
                    .designations
                    .clear(),
                4 => {
                    bad.zones
                        .iter_mut()
                        .flat_map(|zone| &mut zone.cards)
                        .flat_map(|row| &mut row.designations)
                        .find(|tag| tag.kind == PREPARED_SOURCE_DESIGNATION)
                        .unwrap()
                        .slot = 1;
                }
                5 => {
                    bad.zones
                        .iter_mut()
                        .flat_map(|zone| &mut zone.cards)
                        .flat_map(|row| &mut row.designations)
                        .find(|tag| tag.kind == PREPARED_SOURCE_DESIGNATION)
                        .unwrap()
                        .value = TypedValue::Object(SemanticObjectReference::Present(
                        bad.battlefield[0].handle,
                    ));
                }
                6 => {
                    let row = bad
                        .zones
                        .iter_mut()
                        .flat_map(|zone| &mut zone.cards)
                        .find(|row| {
                            row.designations
                                .iter()
                                .any(|tag| tag.kind == PREPARED_SOURCE_DESIGNATION)
                        })
                        .unwrap();
                    let vizier_magic::SemanticRowRepresentation::Known(card) =
                        &mut row.representation
                    else {
                        panic!()
                    };
                    card.face.face = engine
                        .card_pack()
                        .catalog()
                        .card(card.card_definition().unwrap())
                        .unwrap()
                        .default_face;
                }
                7 => {
                    let row = bad
                        .zones
                        .iter_mut()
                        .flat_map(|zone| &mut zone.cards)
                        .find(|row| {
                            row.designations
                                .iter()
                                .any(|tag| tag.kind == PREPARED_SOURCE_DESIGNATION)
                        })
                        .unwrap();
                    row.owner = PlayerId(2);
                    let vizier_magic::SemanticRowRepresentation::Known(card) =
                        &mut row.representation
                    else {
                        panic!()
                    };
                    let CardSubstrate::Virtual { owner, .. } = &mut card.substrate else {
                        panic!()
                    };
                    *owner = row.owner;
                }
                8 => {
                    for zone in &mut bad.zones {
                        zone.cards.retain(|row| {
                            !row.designations
                                .iter()
                                .any(|tag| tag.kind == PREPARED_SOURCE_DESIGNATION)
                        });
                    }
                }
                _ => unreachable!(),
            }
            assert!(
                rebuild(&engine, &bad, &hypothesis).is_err(),
                "accepted Prepared fault {fault} for {viewer:?}"
            );
        }
    }
}

#[test]
fn prepared_public_links_are_identical_across_hidden_twins() {
    let definitions = "definitions {\n  card @hidden_a { name = \"Hidden Preparation Artifact\"; types = [artifact]; }\n  card @hidden_b { name = \"Hidden Preparation Creature\"; types = [creature]; power = 1; toughness = 1; }";
    let source = SOURCE.replace("definitions {", definitions);
    let twin = |hidden: &str| {
        fixture(&source.replace("state {", &format!("state {{\n  zone A.library bottom_to_top {{ card @{hidden} as $hidden_top; }}\n  card @{hidden} as $hidden_hand {{ owner = B; zone = hand; }}")), 1)
    };
    let one = twin("hidden_a");
    let two = twin("hidden_b");
    let graph = one.semantic_reference_graph(PlayerId(1)).unwrap();
    assert_eq!(two.semantic_reference_graph(PlayerId(1)).unwrap(), graph);
    for engine in [&one, &two] {
        let rebuilt = root(engine, PlayerId(1));
        assert_eq!(
            rebuilt.semantic_reference_graph(PlayerId(1)).unwrap(),
            graph
        );
    }
}

#[test]
fn prepared_stack_copy_roots_select_the_spell_face_program() {
    let mut engine = fixture(CONTROL, 2);
    let copy = copy(&engine);
    commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: copy },
        501,
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut recipient = root(&engine, viewer);
        let mut native = engine.clone();
        for next in [502, 503] {
            pass(&mut native, next);
            pass(&mut recipient, next);
        }
        parity(&native, &recipient);
        assert!(objects(&recipient, ZoneKind::Stack).is_empty());
    }
}

#[test]
fn printed_counted_prepare_cost_and_brainstorm_resolve_from_both_recipient_roots() {
    let engine = fixture_with_cards(
        PRINTED,
        0,
        &[
            "Harmonized Trio // Brainstorm",
            "Grizzly Bears",
            "Runeclaw Bear",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut native = engine.clone();
        let mut recipient = root(&engine, viewer);
        activate_printed_trio(&mut native);
        activate_printed_trio(&mut recipient);
        parity(&native, &recipient);

        for game in [&mut native, &mut recipient] {
            let object = copy(game);
            commit(game, PlayerId(1), MagicCommand::CastSpell { object }, 710);
            assert!(objects(game, ZoneKind::Exile).is_empty());
            pass(game, 711);
            let holder = game.project(PlayerId(1)).priority.holder.unwrap();
            let outcome = submit(game, holder, MagicCommand::PassPriority, 712);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
                ),
                "Brainstorm did not reach its ordering choice: {outcome:?}"
            );
            assert!(game.pending_object_group_decision().unwrap().ordered);
        }
        parity(&native, &recipient);

        // A can reconstruct the private choice from its actual hand. The
        // opponent's independently dealt root must still resolve it identically
        // when that root is continued by A.
        let mut chooser_root = root(&recipient, PlayerId(1));
        for game in [&mut native, &mut recipient, &mut chooser_root] {
            let decision = game.pending_object_group_decision().unwrap();
            assert_eq!(decision.authority, PlayerId(1));
            assert_eq!((decision.minimum, decision.maximum), (2, 2));
            let pick = |name| named_prepared_object(game, ZoneKind::Hand, name);
            let command = decision
                .choose(vec![pick("Island"), pick("Forest")])
                .expect("ordered pair from the drawing player's hand");
            commit(game, PlayerId(1), command, 713);
            assert!(objects(game, ZoneKind::Stack).is_empty());
            let (library, hand) = game.hidden_zone_cards(PlayerId(1));
            let id = |name| game.card_pack().id_for_name(name).unwrap();
            assert_eq!(library, [id("Island"), id("Forest"), id("Swamp")]);
            assert_eq!(hand.len(), 2);
            assert!(hand.contains(&id("Plains")) && hand.contains(&id("Mountain")));
        }
        parity(&native, &recipient);
        parity(&native, &chooser_root);
    }
}

fn activate_printed_trio(game: &mut MagicEngine) {
    let battlefield = ZoneKind::Battlefield;
    let source = named_prepared_object(game, battlefield, "Harmonized Trio // Brainstorm");
    let bear = named_prepared_object(game, battlefield, "Grizzly Bears");
    let other = named_prepared_object(game, battlefield, "Runeclaw Bear");
    let outcome = submit(
        game,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        700,
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("Trio did not offer the counted tap payment: {outcome:?}");
    };
    assert_eq!(payment.authority, PlayerId(1));
    assert_eq!(payment.sacrifices.len(), 2);
    assert!(payment.sacrifices.contains(&bear));
    assert!(payment.sacrifices.contains(&other));
    assert!(!payment.sacrifices.contains(&source));
    commit(
        game,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: vizier_magic::ManaPaymentChoice::AutoPay {
                sacrifices: vec![bear, other],
            },
        },
        701,
    );
    pass(game, 702);
    pass(game, 703);
    for object in [source, bear, other] {
        let vizier_magic::state::ObjectRole::Permanent(permanent) =
            &game.state().objects().get(object).unwrap().role
        else {
            panic!("Trio or helper left the battlefield during payment");
        };
        assert!(permanent.tapped);
    }
    assert!(game.prepared_spell_copy(source).is_some());
}

fn named_prepared_object(game: &MagicEngine, zone: ZoneKind, name: &str) -> vizier_core::ObjectId {
    let flow = game.state().active_flow_context().unwrap();
    let owner = (zone == ZoneKind::Hand).then_some(PlayerId(1));
    let location = flow.location(zone, owner).unwrap();
    let definition = game.card_pack().id_for_name(name).unwrap();
    flow.objects_in(location)
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            game.state()
                .objects()
                .get(*object)
                .and_then(|row| row.representation.card_like())
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == Some(definition)
        })
        .expect("printed card in expected zone")
}
