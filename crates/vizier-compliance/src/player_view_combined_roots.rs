//! Independent recipient roots for combined mechanics.
use super::*;
pub(super) fn reconstruct() {
    use vizier_core::{MatchId, PlayerId};
    use vizier_magic::{MagicEngine, SemanticRootHypothesis};
    use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};
    for (relative, count, hold) in [
        (
            "foundation/03-combat/ninjutsu-hand-tapped-attacking",
            3,
            true,
        ),
        ("foundation/02-casting/rebound-hand-instant", 8, false),
        ("foundation/02-casting/mutate-over", 2, false),
        ("foundation/02-casting/mutate-under", 2, false),
        ("foundation/02-casting/mutate-repeated", 4, false),
    ] {
        let compiler = crate::CasePackCompiler::for_named_cards(&[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Dokuchi Shadow-Walker",
            "Seagraf Skaab",
        ])
        .unwrap();
        let path = format!("compliance/cases/{relative}.mtg");
        let mut source = std::fs::read_to_string(
            std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(&path),
        )
        .unwrap();
        if hold {
            source = source.replace(
                "ability printed 1 choosing",
                "ability printed 1 hold choosing",
            );
        }
        let parsed = crate::parse_input(&source, &path).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = crate::elaborate_input(parsed, &pack).unwrap();
        input.actions.truncate(count);
        let built = crate::build_fixture(&input, pack).unwrap();
        let executed = crate::execute_fixture(built, &input).unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "{path}"
        );
        let engine = executed.fixture.engine;
        let graph = engine.semantic_reference_graph(PlayerId(1)).expect(&path);
        let bytes = encode_reference_graph(&graph).unwrap();
        let decoded = decode_reference_graph(&bytes, engine.card_pack()).unwrap();
        assert_eq!(decoded, graph);
        let mut hypothesis = SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
            ..Default::default()
        };
        for player in engine.players() {
            let (library, hand) = engine.hidden_zone_cards(player);
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(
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
        // Assign the unique returned physical witness as root-only truth.
        for snapshot in &graph.snapshots {
            if !matches!(
                snapshot.incarnation,
                vizier_magic::SemanticIncarnation::Departed(_)
            ) || snapshot.representation.is_token()
            {
                continue;
            }
            let definition = snapshot.representation.card_definition().unwrap();
            let matches = graph
                .recipient_hand
                .iter()
                .filter(|card| card.definition == definition && snapshot.owner == graph.viewer)
                .map(|card| card.handle)
                .chain(
                    graph
                        .zones
                        .iter()
                        .flat_map(|zone| &zone.cards)
                        .filter(|card| {
                            card.owner == snapshot.owner
                                && representation_contains_definition(
                                    &card.representation,
                                    definition,
                                )
                        })
                        .map(|card| card.handle),
                )
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), 1, "unique fixture successor in {path}");
            hypothesis.successors.insert(snapshot.handle, matches[0]);
        }
        if hold {
            let mut missing = decoded.clone();
            let announcement = missing
                .stack
                .iter_mut()
                .find_map(|entry| entry.references.activated.as_mut())
                .expect("ninjutsu announcement");
            announcement.ninjutsu = None;
            assert!(
                MagicEngine::from_semantic_graph(
                    MatchId([243; 16]),
                    [243; 32],
                    engine.card_pack().clone(),
                    &missing,
                    &hypothesis
                )
                .is_err(),
                "missing ninjutsu defender must be refused"
            );
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([244; 16]),
            [244; 32],
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
        )
        .unwrap_or_else(|error| panic!("independent {path}: {error:?}"));
        assert_eq!(
            root.semantic_reference_graph(PlayerId(1)).unwrap(),
            graph,
            "independent {path}"
        );
    }
}
