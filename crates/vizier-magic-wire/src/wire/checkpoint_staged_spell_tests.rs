use super::*;
use vizier_core::Hash256;
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    SemanticLocation, SemanticObjectReference, SemanticReferenceTarget, SemanticRegionHandle,
    SemanticRootHypothesis, ViewerProjection,
};

const TRANSMUTE: &str = "00000000-0000-4000-8000-000000000981";
const FODDER: &str = "00000000-0000-4000-8000-000000000982";
const RESULT: &str = "00000000-0000-4000-8000-000000000983";
const ALTERNATE: &str = "00000000-0000-4000-8000-000000000984";

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000981","name":"Checkpoint Transmutation","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Sacrifice an artifact. If you do, search your library for an artifact card. If that card's mana value is less than or equal to the sacrificed artifact's mana value, put it onto the battlefield. If it's greater, you may pay {X}, where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle."}
{"oracle_id":"00000000-0000-4000-8000-000000000982","name":"Checkpoint Zero-Mana Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000983","name":"Checkpoint Three-Mana Relic","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000984","name":"Checkpoint Four-Mana Relic","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#;

fn player_view(engine: &MagicEngine, viewer: PlayerId) -> vizier_magic::PlayerView {
    let pack = engine.card_pack();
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
        .unwrap_or_else(|error| panic!("viewer {viewer:?}: {error:?}"))
}

fn true_hypothesis(
    view: &vizier_magic::PlayerView,
    result: vizier_content_magic::CardDefId,
) -> SemanticRootHypothesis {
    let graph = view.recipient().graph();
    let mut hypothesis = SemanticRootHypothesis {
        rights: view.recipient().rights().clone(),
        ..SemanticRootHypothesis::default()
    };
    hypothesis.libraries.insert(PlayerId(1), vec![result]);
    hypothesis.libraries.insert(PlayerId(2), vec![result]);
    hypothesis.hands.insert(PlayerId(1), Vec::new());
    hypothesis.hands.insert(PlayerId(2), vec![result; 3]);
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .collect::<Vec<_>>();
    for snapshot in graph
        .snapshots
        .iter()
        .filter(|snapshot| !snapshot.representation.is_token())
    {
        if let Some(row) = rows.iter().find(|row| {
            row.owner == snapshot.owner
                && row.representation.card_definition() == snapshot.representation.card_definition()
                && !hypothesis
                    .successors
                    .values()
                    .any(|used| *used == row.handle)
        }) {
            hypothesis.successors.insert(snapshot.handle, row.handle);
        }
    }
    hypothesis
}

fn reach_staged_library_choice(engine: &mut MagicEngine) -> u64 {
    let pack = engine.card_pack();
    let transmute = pack.id_for_oracle(TRANSMUTE).expect("transmute");
    let fodder = pack.id_for_oracle(FODDER).expect("fodder");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut next_command = 1;
    let land = object(engine, mountain, ZoneKind::Hand);
    commit_test_command(
        engine,
        &mut next_command,
        p1,
        MagicCommand::PlayLand { object: land },
    );
    let fodder_card = object(engine, fodder, ZoneKind::Hand);
    commit_test_command(
        engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell {
            object: fodder_card,
        },
    );
    commit_test_command(engine, &mut next_command, p1, MagicCommand::PassPriority);
    commit_test_command(engine, &mut next_command, p2, MagicCommand::PassPriority);
    let spell = object(engine, transmute, ZoneKind::Hand);
    commit_test_command(
        engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell { object: spell },
    );
    commit_test_command(engine, &mut next_command, p1, MagicCommand::PassPriority);
    let MagicOutcome::SuspendedObjectChoice(sacrifice) = engine.submit(
        player_meta(engine, p2, next_command),
        MagicCommand::PassPriority,
    ) else {
        panic!("staged sacrifice did not suspend");
    };
    let fodder_permanent = object(engine, fodder, ZoneKind::Battlefield);
    let sacrifice_answer = sacrifice
        .choose(fodder_permanent)
        .expect("sacrifice candidate");
    assert!(matches!(
        engine.submit(player_meta(engine, p1, next_command), sacrifice_answer),
        MagicOutcome::Committed(_)
    ));
    next_command
}

#[test]
fn checkpoint_restores_two_committed_stages_of_one_spell_resolution() {
    let pack = CardPack::from_json_lines(CARDS).expect("staged spell pack");
    let transmute = pack.id_for_oracle(TRANSMUTE).expect("transmute");
    let fodder = pack.id_for_oracle(FODDER).expect("fodder");
    let result = pack.id_for_oracle(RESULT).expect("result");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [19; 32],
        pack.clone(),
        [
            (p1, vec![result, mountain, fodder, transmute]),
            (p2, vec![result, result, result, result]),
        ],
        3,
    )
    .expect("engine");
    let next_command = reach_staged_library_choice(&mut engine);
    let graph = engine
        .semantic_reference_graph(p1)
        .expect("staged search graph");
    assert!(graph.pending_object_choice.is_some());
    let acting = player_view(&engine, p1);
    assert_eq!(
        acting
            .recipient()
            .graph()
            .pending_object_choice
            .as_ref()
            .expect("bound library choice")
            .inspected
            .len(),
        1
    );
    let waiting = player_view(&engine, p2);
    assert!(waiting.recipient().graph().pending);
    assert!(waiting.recipient().graph().pending_object_choice.is_none());
    assert!(waiting.recipient().graph().visible_library.is_empty());
    let root = MagicEngine::from_semantic_graph(
        MatchId([66; 16]),
        [67; 32],
        pack.clone(),
        acting.recipient().graph(),
        &true_hypothesis(&acting, result),
    )
    .expect("staged search root");
    assert!(root.pending_object_choice_decision().is_some());

    let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
        .expect("first staged checkpoint");
    let mut compact_restored = decode_checkpoint_bytes(
        &encode_compacted_checkpoint_bytes(&engine).expect("first compact checkpoint"),
        pack.clone(),
    )
    .expect("first compact restore");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(compact_restored.state(), engine.state());
    for viewer in [p1, p2] {
        assert_eq!(compact_restored.project(viewer), engine.project(viewer));
        assert_eq!(
            player_view(&compact_restored, viewer),
            player_view(&engine, viewer)
        );
    }
    let search = restored
        .pending_object_choice_decision()
        .expect("library choice");
    assert_eq!(search.candidates.len(), 1);
    let selected = search.candidates[0];
    let answer = search.choose(selected).expect("select result");
    let expected = restored.submit(player_meta(&restored, p1, next_command), answer.clone());
    assert!(matches!(expected, MagicOutcome::Committed(_)));
    assert_eq!(
        compact_restored.submit(player_meta(&compact_restored, p1, next_command), answer),
        expected
    );
    assert_eq!(compact_restored.state(), restored.state());

    let restored_again = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack.clone())
        .expect("second staged checkpoint");
    let compact_again = decode_checkpoint_bytes(
        &encode_compacted_checkpoint_bytes(&compact_restored).expect("second compact checkpoint"),
        pack,
    )
    .expect("second compact restore");
    assert_eq!(
        restored_again.serialization_record(),
        restored.serialization_record()
    );
    assert!(restored_again.pending_payment().is_some());
    assert!(compact_again.pending_payment().is_some());
    assert_eq!(compact_again.state(), restored_again.state());
    let opponent = player_view(&compact_again, p2);
    let spell = opponent
        .recipient()
        .graph()
        .stack
        .iter()
        .find(|row| row.spell.is_some())
        .expect("resolving spell");
    assert_eq!(spell.references.ordered.len(), 1);
    assert_eq!(
        spell
            .spell
            .as_ref()
            .expect("card row")
            .references
            .ordered
            .len(),
        1
    );
    assert!(opponent.recipient().graph().pending);
    assert!(opponent.recipient().graph().pending_payment.is_none());
    assert!(opponent.recipient().graph().visible_library.is_empty());
    assert_eq!(
        opponent
            .view()
            .zones
            .iter()
            .filter(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(p1))
            .map(|zone| zone.cards.len())
            .sum::<usize>(),
        0
    );
    let acting = player_view(&compact_again, p1);
    let acting_spell = acting
        .recipient()
        .graph()
        .stack
        .iter()
        .find(|row| row.spell.is_some())
        .expect("acting spell");
    assert_eq!(acting_spell.references.ordered.len(), 2);
    assert!(matches!(
        acting_spell.references.ordered[1],
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle))
            if acting.recipient().graph().visible_library.iter().any(|card| card.handle == handle)
    ));
    let root = MagicEngine::from_semantic_graph(
        MatchId([68; 16]),
        [69; 32],
        compact_again.card_pack().clone(),
        acting.recipient().graph(),
        &true_hypothesis(&acting, result),
    )
    .expect("staged payment root");
    assert!(root.pending_payment().is_some());
    for viewer in [p1, p2] {
        assert_eq!(
            compact_again.project(viewer),
            restored_again.project(viewer)
        );
        assert_eq!(
            player_view(&compact_again, viewer),
            player_view(&restored_again, viewer)
        );
    }
}

#[test]
fn staged_library_inspection_keeps_opponent_view_identical() {
    let pack = CardPack::from_json_lines(CARDS).expect("staged spell pack");
    let result = pack.id_for_oracle(RESULT).expect("result");
    let alternate = pack.id_for_oracle(ALTERNATE).expect("alternate");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let fodder = pack.id_for_oracle(FODDER).expect("fodder");
    let transmute = pack.id_for_oracle(TRANSMUTE).expect("transmute");
    let make = |hidden| {
        MagicEngine::new_with_opening_hands(
            MatchId([6; 16]),
            [19; 32],
            pack.clone(),
            [
                (PlayerId(1), vec![hidden, mountain, fodder, transmute]),
                (PlayerId(2), vec![result; 4]),
            ],
            3,
        )
        .expect("engine")
    };
    let mut first = make(result);
    let mut second = make(alternate);
    let first_command = reach_staged_library_choice(&mut first);
    let second_command = reach_staged_library_choice(&mut second);
    let private_first = player_view(&first, PlayerId(2));
    let private_second = player_view(&second, PlayerId(2));
    assert!(private_first.recipient().graph().pending);
    assert!(
        private_first
            .recipient()
            .graph()
            .pending_object_choice
            .is_none()
    );
    assert_eq!(private_first, private_second);
    assert_eq!(
        crate::encode_player_view(&private_first).expect("first bytes"),
        crate::encode_player_view(&private_second).expect("second bytes")
    );
    for (engine, command) in [(&mut first, first_command), (&mut second, second_command)] {
        let search = engine
            .pending_object_choice_decision()
            .expect("library choice");
        let selected = search.candidates[0];
        let answer = search.choose(selected).expect("candidate");
        assert!(matches!(
            engine.submit(player_meta(engine, PlayerId(1), command), answer),
            MagicOutcome::Committed(_)
        ));
    }
    let pending_first = player_view(&first, PlayerId(2));
    let pending_second = player_view(&second, PlayerId(2));
    assert!(pending_first.recipient().graph().visible_library.is_empty());
    assert!(
        pending_second
            .recipient()
            .graph()
            .visible_library
            .is_empty()
    );
    assert_eq!(
        crate::encode_player_view(&pending_first).expect("first pending bytes"),
        crate::encode_player_view(&pending_second).expect("second pending bytes")
    );
    for (engine, command, definition) in [
        (&mut first, first_command, result),
        (&mut second, second_command, alternate),
    ] {
        let payment = engine.pending_payment().expect("private payment");
        let choice = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        };
        assert!(matches!(
            engine.submit(player_meta(engine, PlayerId(1), command), choice),
            MagicOutcome::Committed(_)
        ));
        let opponent = player_view(engine, PlayerId(2));
        assert!(opponent.recipient().graph().zones.iter().any(|zone| {
            zone.cards
                .iter()
                .any(|card| card.representation.card_definition() == Some(definition))
        }));
    }
    let revealed_first = player_view(&first, PlayerId(2));
    let revealed_second = player_view(&second, PlayerId(2));
    assert_ne!(
        crate::encode_player_view(&revealed_first).expect("revealed first"),
        crate::encode_player_view(&revealed_second).expect("revealed second")
    );
}
