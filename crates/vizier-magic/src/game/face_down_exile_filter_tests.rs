//! A card that is face down in exile has no characteristics (rule 406.3a).
use crate::CardPack;
use crate::game::MagicEngine;
use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{self, Driver};
use crate::state::{ObjectReference, ObjectRole, Representation, ZoneKind};
use vizier_content_magic::{PermanentType, RegionCardType};
use vizier_core::{MatchId, PlayerId};

/// The exiled cards that a filter on creature cards keeps: the query that
/// `SelectMatching` asks for each member of the exile region.
fn creature_cards_in_exile(engine: &MagicEngine) -> (usize, usize) {
    let query = engine.rules_query();
    let exiled = engine.objects_in(engine.location(ZoneKind::Exile, None));
    let kept = exiled
        .iter()
        .filter(|card| {
            query.object_has_any_region_card_type(
                &ObjectReference::Live(**card),
                &[RegionCardType::Permanent(PermanentType::Creature)],
            ) == Some(true)
        })
        .count();
    (kept, exiled.len())
}

fn root(engine: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    let mut projection = crate::ViewerProjection::for_player_view(viewer, 1);
    let cursor = crate::recipient::ObservationCursor::new(
        crate::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.pack.ruleset().hash(),
            content: engine.pack.canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        crate::recipient::Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("view");
    let truth = test_support::recipient_audit_truth(engine, &projection, &view);
    MagicEngine::from_semantic_graph(
        MatchId([93; 16]),
        [94; 32],
        engine.pack.clone(),
        view.recipient().graph(),
        &truth,
    )
    .unwrap_or_else(|error| panic!("root of {viewer:?}: {error:?}"))
}

#[test]
fn a_filter_on_creature_cards_keeps_no_face_down_exiled_card() {
    let cards = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000fd01","name":"Generic Human","layout":"normal","mana_cost":"{2}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000fd02","name":"Generic Draw","layout":"normal","mana_cost":"{3}","type_line":"Sorcery","oracle_text":"Draw a card."}"#,
    ]
    .join("\n");
    let pack = CardPack::from_json_lines(&cards).unwrap();
    let human = pack.id_for_name("Generic Human").unwrap();
    let draw = pack.id_for_name("Generic Draw").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([93; 16]),
        [93; 32],
        pack,
        [
            (PlayerId(1), vec![draw; 10]),
            (PlayerId(2), vec![human; 10]),
        ],
        2,
    )
    .unwrap();
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    test_support::move_to_zone(
        &mut engine,
        card,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        900,
    );
    assert_eq!(creature_cards_in_exile(&engine), (1, 1), "face up");
    let card = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    let Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(card)
        .expect("exiled card")
        .representation
    else {
        panic!("card");
    };
    card.face.face_down = Some(super::face_down_cast::FACE_DOWN_EXILED_CARD);
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);

    assert_eq!(creature_cards_in_exile(&engine), (0, 1));
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            creature_cards_in_exile(&root(&engine, viewer)),
            (0, 1),
            "root of {viewer:?}"
        );
    }
}
