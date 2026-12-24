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

const SCAVENGER: &str = "00000000-0000-4000-8000-000000000985";

const CAPTURE_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000983","name":"Checkpoint Three-Mana Relic","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000985","name":"Checkpoint Scavenger","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","oracle_text":"When this creature enters, you may discard a card. If you do, search your library for a creature card with mana value equal to the discarded card's mana value, reveal it, put it into your hand, then shuffle.","power":"1","toughness":"1"}"#;

/// Cast the scavenger, accept its offer and discard. The search then waits.
fn reach_search_after_discard(engine: &mut MagicEngine) -> u64 {
    let scavenger = engine
        .card_pack()
        .id_for_oracle(SCAVENGER)
        .expect("scavenger");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut next_command = 1;
    let spell = object(engine, scavenger, ZoneKind::Hand);
    commit_test_command(
        engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell { object: spell },
    );
    commit_test_command(engine, &mut next_command, p1, MagicCommand::PassPriority);
    commit_test_command(engine, &mut next_command, p2, MagicCommand::PassPriority);
    commit_test_command(engine, &mut next_command, p1, MagicCommand::PassPriority);
    let outcome = engine.submit(
        player_meta(engine, p2, next_command),
        MagicCommand::PassPriority,
    );
    // The resolution writes that the ability resolves before it asks, so the
    // pass commits and the offer waits.
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let offer = engine.pending_value_decision().expect("discard offer");
    let accept = MagicCommand::ChooseValue {
        decision_id: offer.id,
        decision_revision: offer.expected_revision,
        value: crate::state::DecisionValue::Bool(true),
    };
    let command = engine.pending_command_id().expect("pending offer").0;
    let outcome = engine.submit(player_meta(engine, p1, command), accept);
    let discard = engine
        .pending_object_group_decision()
        .unwrap_or_else(|| panic!("discard choice: {outcome:?}"));
    assert_eq!((discard.minimum, discard.maximum), (1, 1));
    let answer = discard
        .choose(vec![discard.candidates[0]])
        .expect("discard candidate");
    let command = engine.pending_command_id().expect("pending discard").0;
    let outcome = engine.submit(player_meta(engine, p1, command), answer);
    let search = engine
        .pending_object_group_decision()
        .unwrap_or_else(|| panic!("search: {outcome:?}"));
    assert_eq!((search.minimum, search.maximum), (0, 1));
    engine.pending_command_id().expect("pending search").0
}

/// The answer of `player` in a root that was built from a view. The root has
/// its own match and files its pending command under the player's number.
fn root_meta(root: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: root.match_id(),
        actor: ActorId(u64::from(player.0)),
        ..player_meta(
            root,
            player,
            root.pending_command_id().expect("pending root command").0,
        )
    }
}

/// Rules 608.2c, 608.2h and 701.23. The search reads the card that the
/// completed discard captured. Both views decode, the checkpoint and the
/// root of the searcher hold that capture, and each resumes the search.
#[test]
fn checkpoint_and_root_keep_the_capture_of_a_completed_discard() {
    let pack = CardPack::from_json_lines(CAPTURE_CARDS).expect("capture pack");
    let relic = pack.id_for_oracle(RESULT).expect("relic");
    let scavenger = pack.id_for_oracle(SCAVENGER).expect("scavenger");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [19; 32],
        pack.clone(),
        [
            (p1, vec![relic, relic, relic, scavenger]),
            (p2, vec![relic, relic, relic, relic]),
        ],
        3,
    )
    .expect("engine");
    let command = reach_search_after_discard(&mut engine);
    let acting = player_view(&engine, p1);
    let waiting = player_view(&engine, p2);
    assert!(acting.recipient().graph().pending_object_group.is_some());
    assert!(waiting.recipient().graph().pending);
    assert!(waiting.recipient().graph().pending_object_group.is_none());
    assert!(waiting.recipient().graph().visible_library.is_empty());
    for view in [&acting, &waiting] {
        let bytes = crate::encode_player_view(view).expect("view bytes");
        assert_eq!(
            &crate::decode_player_view(&bytes, &pack).expect("decoded view"),
            view
        );
    }
    let mut hypothesis = true_hypothesis(&acting, relic);
    hypothesis.hands.insert(p1, vec![relic]);
    let mut root = MagicEngine::from_semantic_graph(
        MatchId([66; 16]),
        [67; 32],
        pack.clone(),
        acting.recipient().graph(),
        &hypothesis,
    )
    .expect("searcher root");

    let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
        .expect("search checkpoint");
    let mut compacted = decode_checkpoint_bytes(
        &encode_compacted_checkpoint_bytes(&engine).expect("compact checkpoint"),
        pack,
    )
    .expect("compact restore");
    for viewer in [p1, p2] {
        assert_eq!(player_view(&restored, viewer), player_view(&engine, viewer));
        assert_eq!(
            player_view(&compacted, viewer),
            player_view(&engine, viewer)
        );
    }
    let search = engine
        .pending_object_group_decision()
        .expect("library search");
    assert_eq!(search.candidates.len(), 1);
    let answer = search
        .choose(vec![search.candidates[0]])
        .expect("found card");
    let meta = player_meta(&engine, p1, command);
    let expected = engine.submit(meta, answer.clone());
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    assert_eq!(restored.submit(meta, answer.clone()), expected);
    assert_eq!(compacted.submit(meta, answer), expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(compacted.state(), engine.state());

    let search = root
        .pending_object_group_decision()
        .expect("search of the root");
    assert_eq!(search.candidates.len(), 1);
    let answer = search
        .choose(vec![search.candidates[0]])
        .expect("found card of the root");
    let outcome = root.submit(root_meta(&root, p1), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

const VANILLA: &str = "00000000-0000-4000-8000-000000000986";
const TITHE: &str = "00000000-0000-4000-8000-000000000987";
const WASTE: &str = "00000000-0000-4000-8000-000000000989";

const OBJECT_LOOP_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000983","name":"Checkpoint Three-Mana Relic","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000986","name":"Checkpoint Vanilla","layout":"normal","mana_cost":"{0}","type_line":"Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000989","name":"Checkpoint Waste","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}.","produced_mana":["C"]}
{"oracle_id":"00000000-0000-4000-8000-000000000987","name":"Checkpoint Tithe","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Destroy all creatures."}"#;

/// The cards with the tithe's spell program replaced by "For each creature,
/// its controller sacrifices it unless they pay {1}." The grammar reads that
/// offer from no card text, so the test states its instructions.
fn object_loop_pack() -> CardPack {
    let pack = CardPack::from_json_lines(OBJECT_LOOP_CARDS).expect("object loop pack");
    let controller = serde_json::json!({"kind":"ControllerOf","args":{"kind":"Bound","args":0}});
    let program = vizier_content_magic_compiler::oracle_node::spell_program_from_ir(serde_json::json!({
        "kind":"Spell","args":{"announcement":{"targets":[],"modes":null},"body":{"instructions":[
            {"kind":"ForEachObject","args":{
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                    "filter":{"kind":"CardType","args":"Creature"}}},
                "binding":0,
                "body":{"instructions":[
                    {"kind":"Effect","args":{"result":1,"operation":{"kind":"PayCost","args":{
                        "player":controller,"cost":{"parts":[{"Mana":[{"Generic":1}]}]},"optional":true}}}},
                    {"kind":"If","args":{
                        "condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":1}},
                        "then":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":{"kind":"Sacrifice","args":{
                            "players":{"kind":"One","args":controller},
                            "objects":{"kind":"One","args":{"kind":"Bound","args":0}},
                            "choose":null}}}}]},
                        "otherwise":{"instructions":[]}}}
                ]}}}
        ]}}
    }))
    .expect("loop program");
    let tithe = pack.id_for_oracle(TITHE).expect("tithe");
    let id = pack.abilities(tithe)[0]
        .programs
        .resolution
        .expect("spell program");
    let mut catalog = pack.catalog().clone();
    catalog.programs[usize::try_from(id.index()).expect("program index")] = program;
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash)
        .expect("object loop catalog")
}

/// The refusal of the payment that the waiting visit of the loop offers.
fn refusal(engine: &MagicEngine) -> MagicCommand {
    let offer = engine.pending_payment().expect("offer of a visit");
    MagicCommand::ChoosePayment {
        decision_id: offer.id,
        decision_revision: offer.expected_revision,
        choice: crate::ManaPaymentChoice::Cancel,
    }
}

/// Refuse the payment that the waiting visit of the loop offers.
fn refuse_visit(engine: &mut MagicEngine) -> MagicOutcome {
    let answer = refusal(engine);
    let command = engine.pending_command_id().expect("pending visit").0;
    engine.submit(player_meta(engine, PlayerId(1), command), answer)
}

/// Rules 101.4, 118.12a and 608.2f. A loop over objects waits in its second
/// visit. Both views decode, the checkpoint and the root of the payer hold the
/// visit, and each asks it again and then takes both unpaid creatures.
#[test]
fn checkpoint_and_root_resume_a_visit_of_a_loop_over_objects() {
    let pack = object_loop_pack();
    let relic = pack.id_for_oracle(RESULT).expect("relic");
    let vanilla = pack.id_for_oracle(VANILLA).expect("vanilla");
    let tithe = pack.id_for_oracle(TITHE).expect("tithe");
    let waste = pack.id_for_oracle(WASTE).expect("waste");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    // The payer holds all four of its cards. Its land lets it pay, so that
    // each visit of the loop offers the payment (rules 118.3 and 608.2d).
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [19; 32],
        pack.clone(),
        [
            (p1, vec![vanilla, vanilla, waste, tithe]),
            (p2, vec![relic, relic, relic, relic, relic]),
        ],
        4,
    )
    .expect("engine");
    let mut next_command = 1;
    let land = object(&engine, waste, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PlayLand { object: land },
    );
    for definition in [vanilla, vanilla] {
        let spell = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next_command,
            p1,
            MagicCommand::CastSpell { object: spell },
        );
        for player in [p1, p2] {
            commit_test_command(
                &mut engine,
                &mut next_command,
                player,
                MagicCommand::PassPriority,
            );
        }
    }
    let spell = object(&engine, tithe, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell { object: spell },
    );
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    let first = engine.submit(
        player_meta(&engine, p2, next_command),
        MagicCommand::PassPriority,
    );
    assert!(
        matches!(first, MagicOutcome::SuspendedPayment(_)),
        "{first:?}"
    );
    let second = refuse_visit(&mut engine);
    assert!(
        matches!(second, MagicOutcome::SuspendedPayment(_)),
        "{second:?}"
    );

    let acting = player_view(&engine, p1);
    let waiting = player_view(&engine, p2);
    assert!(waiting.recipient().graph().pending);
    for view in [&acting, &waiting] {
        let bytes = crate::encode_player_view(view).expect("view bytes");
        assert_eq!(
            &crate::decode_player_view(&bytes, &pack).expect("decoded view"),
            view
        );
    }
    let mut hypothesis = true_hypothesis(&acting, relic);
    hypothesis.libraries.insert(p1, Vec::new());
    hypothesis.hands.insert(p2, vec![relic; 4]);
    let mut root = MagicEngine::from_semantic_graph(
        MatchId([66; 16]),
        [67; 32],
        pack.clone(),
        acting.recipient().graph(),
        &hypothesis,
    )
    .expect("payer root");
    let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
        .expect("visit checkpoint");
    let mut compacted = decode_checkpoint_bytes(
        &encode_compacted_checkpoint_bytes(&engine).expect("compact checkpoint"),
        pack,
    )
    .expect("compact restore");
    for viewer in [p1, p2] {
        assert_eq!(player_view(&restored, viewer), player_view(&engine, viewer));
        assert_eq!(
            player_view(&compacted, viewer),
            player_view(&engine, viewer)
        );
    }
    let expected = refuse_visit(&mut engine);
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    assert_eq!(refuse_visit(&mut restored), expected);
    assert_eq!(refuse_visit(&mut compacted), expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(compacted.state(), engine.state());
    let answer = refusal(&root);
    let outcome = root.submit(root_meta(&root, p1), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(root.pending_payment().is_none());
}

const CULTIVATOR: &str = "00000000-0000-4000-8000-000000000988";

const REPEAT_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000988","name":"Checkpoint Cultivator","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","oracle_text":"When this creature enters, you may put a land card from your hand onto the battlefield tapped. If you do, draw a card and repeat this process.","power":"1","toughness":"1"}
{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#;

/// Rules 608.2c and 608.2d. A repeated process waits in each pass. Every
/// wait restores from a checkpoint and resumes to the same state, also after
/// an earlier pass moved a land and drew a card.
#[test]
fn checkpoint_resumes_each_wait_of_a_repeated_process() {
    let pack = CardPack::from_json_lines(REPEAT_CARDS).expect("repeated process pack");
    let cultivator = pack.id_for_oracle(CULTIVATOR).expect("cultivator");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [19; 32],
        pack.clone(),
        [
            (p1, vec![mountain, mountain, mountain, mountain, cultivator]),
            (p2, vec![mountain, mountain, mountain, mountain]),
        ],
        3,
    )
    .expect("engine");
    let mut next_command = 1;
    let spell = object(&engine, cultivator, ZoneKind::Hand);
    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::CastSpell { object: spell },
    );
    for player in [p1, p2, p1] {
        commit_test_command(
            &mut engine,
            &mut next_command,
            player,
            MagicCommand::PassPriority,
        );
    }
    let entered = engine.submit(
        player_meta(&engine, p2, next_command),
        MagicCommand::PassPriority,
    );
    let mut accepted = 0;
    for _ in 0..8 {
        let answer = if let Some(offer) = engine.pending_value_decision() {
            // Two passes put a land, and the third is declined.
            accepted += 1;
            MagicCommand::ChooseValue {
                decision_id: offer.id,
                decision_revision: offer.expected_revision,
                value: crate::state::DecisionValue::Bool(accepted <= 2),
            }
        } else if let Some(choice) = engine.pending_object_group_decision() {
            choice
                .choose(vec![choice.candidates[0]])
                .expect("a land card")
        } else {
            break;
        };
        for viewer in [p1, p2] {
            let view = player_view(&engine, viewer);
            let bytes = crate::encode_player_view(&view).expect("view bytes");
            assert_eq!(
                crate::decode_player_view(&bytes, &pack).expect("decoded view"),
                view
            );
        }
        let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
            .expect("checkpoint of a pass");
        let command = engine.pending_command_id().expect("pending pass").0;
        let meta = player_meta(&engine, p1, command);
        let expected = engine.submit(meta, answer.clone());
        assert_eq!(restored.submit(meta, answer), expected, "{entered:?}");
        assert_eq!(restored.state(), engine.state());
    }
    assert_eq!(accepted, 3, "{entered:?}");
    assert!(engine.pending_value_decision().is_none());
}
