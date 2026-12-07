//! The same printed definition can represent physical or conjured inventory.
use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::{CardSubstrate, MagicEventKind, VirtualObjectKind};
use vizier_magic::{
    HypotheticalPosition, MagicEngine, PlayerView, SemanticLocation, SemanticNamedConjureKnowledge,
    SemanticRegionHandle, ViewerProjection, sample_root_hypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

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

#[test]
fn named_conjure_roundtrip_keeps_physical_twin_and_observer_slots_private() {
    let source = include_str!(
        "../../../compliance/cases/foundation/digital-conjure/wingsteed-named-hand.mtg"
    );
    let compiler =
        crate::CasePackCompiler::for_named_cards(&["Wingsteed Trainer", "Stormfront Pegasus"])
            .unwrap();
    let input = crate::parse_input(source, "Wingsteed Trainer").unwrap();
    let pack = compiler.compile_fixture(&input).unwrap();
    let trainer = pack.id_for_name("Wingsteed Trainer").unwrap();
    let pegasus = pack.id_for_name("Stormfront Pegasus").unwrap();
    let closure = pack
        .catalog()
        .definition_closure(&BTreeSet::from([trainer]))
        .unwrap();
    assert!(
        closure
            .rows()
            .contains(&vizier_content_magic::catalog_closure::DefinitionRow::Card(
                pegasus
            ))
    );
    let input = crate::elaborate_input(input, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    let fixture = executed.fixture;
    let engine = &fixture.engine;
    let owner = fixture.players["A"];
    let observer = fixture.players["B"];
    let creations = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            let MagicEventKind::ObjectCreated { object, .. } = &event.kind else {
                return None;
            };
            let CardSubstrate::Virtual {
                kind: VirtualObjectKind::Conjured,
                created_by,
                ..
            } = object.representation.card_like()?.substrate
            else {
                return None;
            };
            assert_eq!(object.provenance.created_by, created_by);
            assert_eq!(event.sequence, created_by);
            Some(object.provenance.lineage)
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(creations.len(), 2);
    for viewer in [owner, observer] {
        let player_view = view(engine, viewer);
        let checkpoint = player_view.recipient();
        let graph = checkpoint.graph();
        assert!(
            graph
                .named_conjured_cards
                .iter()
                .all(|row| (row.owner, row.definition) == (owner, pegasus))
        );
        if viewer == owner {
            assert_eq!(graph.recipient_hand.len(), 3);
            assert_eq!(graph.named_conjured_cards.len(), 2);
            assert!(
                graph
                    .named_conjured_cards
                    .iter()
                    .all(|row| matches!(row.knowledge, SemanticNamedConjureKnowledge::Visible(_)))
            );
        } else {
            assert!(graph.visible_other_hands.is_empty());
            assert_eq!(graph.named_conjured_cards.len(), 1);
            assert!(
                matches!(graph.named_conjured_cards[0].knowledge, SemanticNamedConjureKnowledge::Anonymous(count) if count.get() == 2)
            );
        }
        let decoded =
            decode_reference_graph(&encode_reference_graph(graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(&decoded, graph);
        // The fixture declares one ordinary concealed Pegasus. Every other
        // registered card, including the default profile's land, is public.
        let mut decks = BTreeMap::from([(owner, vec![pegasus]), (observer, vec![])]);
        for row in graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        {
            if let Some(card) = row.representation.known()
                && matches!(card.substrate, CardSubstrate::Components { .. })
            {
                decks
                    .get_mut(&row.owner)
                    .unwrap()
                    .push(card.card_definition().unwrap());
            }
        }
        for scenario in &graph.scenario_cards {
            let cards = decks.get_mut(&scenario.owner).unwrap();
            let index = cards
                .iter()
                .position(|&card| card == scenario.definition)
                .unwrap();
            cards.remove(index);
        }
        let hypothesis = sample_root_hypothesis(
            engine.card_pack(),
            &decoded,
            checkpoint.knowledge(),
            checkpoint.rights(),
            &decks,
            [71; 32],
        )
        .unwrap_or_else(|error| panic!("recipient {viewer:?} hidden inventory sample: {error:?}"));
        let independent = HypotheticalPosition::from_recipient_graph(
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
            [72; 32],
        )
        .unwrap();
        assert_eq!(independent.recipient_graph(viewer).unwrap(), decoded);

        let forged = |graph: &vizier_magic::SemanticReferenceGraph| -> bool {
            decode_reference_graph(&encode_reference_graph(graph).unwrap(), engine.card_pack())
                .is_err()
        };
        let mut duplicate = decoded.clone();
        duplicate
            .named_conjured_cards
            .push(decoded.named_conjured_cards[0]);
        assert!(forged(&duplicate));

        let mut changed = decoded.clone();
        if viewer == owner {
            changed.named_conjured_cards[0].knowledge =
                SemanticNamedConjureKnowledge::Visible(changed.battlefield[0].handle);
            changed.named_conjured_cards.sort_unstable();
            assert!(forged(&changed));
        } else {
            changed.named_conjured_cards[0].knowledge =
                SemanticNamedConjureKnowledge::Anonymous(std::num::NonZeroU32::new(3).unwrap());
            assert!(
                sample_root_hypothesis(
                    engine.card_pack(),
                    &changed,
                    checkpoint.knowledge(),
                    checkpoint.rights(),
                    &decks,
                    [71; 32]
                )
                .is_err()
            );
        }

        let root = MagicEngine::from_semantic_graph(
            MatchId([72; 16]),
            [72; 32],
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
        )
        .unwrap();
        let objects = root.state().objects();
        let twin_substrates = objects
            .iter()
            .filter_map(|(_, object)| object.representation.card_like())
            .filter(|card| card.card_definition() == Some(pegasus))
            .map(|card| &card.substrate)
            .collect::<Vec<_>>();
        assert_eq!(twin_substrates.len(), 3);
        assert_eq!(
            twin_substrates
                .iter()
                .filter(|substrate| matches!(substrate, CardSubstrate::Components { .. }))
                .count(),
            1
        );
    }
}
