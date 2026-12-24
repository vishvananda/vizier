use super::*;
use std::sync::OnceLock;
use vizier_content_magic::{ArtifactError, CatalogError, load_cardpack};
use vizier_content_magic_compiler::{
    CatalogCompilationError, OracleGrammarCompiler, OracleGrammarSnapshot, default_ruleset,
    draft_evidence,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::{PriorityState, ZoneKind};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};

const FOREST: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Forest","layout":"normal","type_line":"Basic Land — Forest"}"#;

fn live_pack(source: &str) -> Vec<u8> {
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    let cards = source
        .lines()
        .map(|line| grammar.compile_json_line(line, &rules).unwrap())
        .collect::<Vec<_>>();
    grammar
        .compile_cardpack_artifact(source, &draft_evidence(&cards).unwrap())
        .unwrap()
}

fn mark_as_published(bytes: &[u8]) -> Vec<u8> {
    let mut pack = load_cardpack(bytes).unwrap();
    pack.manifest.compiler_hash = OracleGrammarSnapshot::compiler_hash();
    encode_cardpack(&pack).unwrap()
}

fn compiler() -> PreparedMtgCompiler {
    PreparedMtgCompiler::prepare_published(published_base(), FOREST.as_bytes()).unwrap()
}
fn local(revision: u32) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "local_id":{"namespace":"00000000-0000-4000-8000-000000000001","card":"00000000-0000-4000-8000-000000000001","revision":revision},
        "name":"Notebook Insight", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{0}", "oracle_text":"Draw a card."
    })).unwrap()
}

fn published_base() -> Vec<u8> {
    static BASE: OnceLock<Vec<u8>> = OnceLock::new();
    BASE.get_or_init(|| mark_as_published(&live_pack(FOREST)))
        .clone()
}

#[test]
fn published_base_preserves_the_catalog_prefix_and_binds_source_bytes() {
    let bytes = published_base();
    assert!(matches!(
        PreparedMtgCompiler::prepare_published(bytes.clone(), b"{}"),
        Err(AuthoringError::BaseMismatch)
    ));
    assert!(matches!(
        PreparedMtgCompiler::prepare_published(live_pack(FOREST), FOREST.as_bytes()),
        Err(AuthoringError::BaseMismatch)
    ));
    let compiler =
        PreparedMtgCompiler::prepare_published(bytes.clone(), FOREST.as_bytes()).unwrap();
    assert_eq!(compiler.compile_oracle(Vec::new()).unwrap().bytes, bytes);
    let mut source = local(1);
    source.name = "Aardvark".into();
    let overlay = compiler.compile_oracle(vec![source.clone()]).unwrap();
    assert_eq!(
        compiler.compile_oracle(vec![source]).unwrap().bytes,
        overlay.bytes
    );
    let appended = compiler
        .extend_oracle(&overlay.bytes, vec![local(2)])
        .unwrap();
    let official = load_cardpack(&bytes).unwrap();
    let first = load_cardpack(&overlay.bytes).unwrap();
    let next = load_cardpack(&appended.bytes).unwrap();
    assert!(first.catalog.extends_without_relinking(&official.catalog));
    assert!(next.catalog.extends_without_relinking(&first.catalog));
}

#[test]
fn local_identity_revisions_are_distinct_and_never_resolve_as_oracle_ids() {
    let compiler = compiler();
    let a = local(1);
    let b = local(2);
    let first = compiler.compile(vec![a.clone(), b.clone()]).unwrap();
    let reordered = compiler.compile(vec![b.clone(), a.clone()]).unwrap();
    assert_eq!(first.bytes, reordered.bytes);
    let pack = load_cardpack(&first.bytes).unwrap();
    let left = pack
        .catalog
        .id_for_local(a.local_id.as_ref().unwrap())
        .unwrap();
    let right = pack
        .catalog
        .id_for_local(b.local_id.as_ref().unwrap())
        .unwrap();
    assert_ne!(left, right);
    assert!(pack.catalog.id_for_oracle("").is_none());
    let official = pack
        .catalog
        .id_for_oracle("00000000-0000-4000-8000-000000000001")
        .unwrap();
    assert_ne!(official, left);
    assert_ne!(official, right);
    assert_eq!(pack.catalog.card(left).unwrap().oracle_id, "");
    assert_eq!(first.definitions.len(), 2);
    assert_eq!(encode_cardpack(&pack).unwrap(), first.bytes);
    assert_eq!(
        pack.coverage
            .cards
            .iter()
            .filter(|card| card.status == CoverageStatus::LocalValidated)
            .count(),
        2
    );
    assert_ne!(
        compiler.compile(vec![a]).unwrap().catalog_hash,
        compiler.compile(vec![b]).unwrap().catalog_hash
    );
}

#[test]
fn official_artifact_round_trips_byte_for_byte_and_empty_overlay_is_exact_base() {
    let bytes = published_base();
    let pack = load_cardpack(&bytes).unwrap();
    assert_eq!(encode_cardpack(&pack).unwrap(), bytes);
    assert!(
        pack.catalog
            .cards
            .iter()
            .all(|card| card.local_id.is_none())
    );
    let compiler =
        PreparedMtgCompiler::prepare_published(bytes.clone(), FOREST.as_bytes()).unwrap();
    assert_eq!(compiler.compile(Vec::new()).unwrap().bytes, bytes);
}

#[test]
fn rejects_mismatched_base_invalid_identity_duplicates_and_unsupported_rules_without_mutating_base()
{
    let bytes = published_base();
    let different_source = FOREST.replace("Forest", "Different Forest");
    assert!(matches!(
        PreparedMtgCompiler::prepare_published(bytes, different_source.as_bytes()),
        Err(AuthoringError::BaseMismatch)
    ));
    let compiler = compiler();
    let before = compiler.compile(Vec::new()).unwrap().bytes;
    let source = local(1);
    assert!(matches!(
        compiler.compile(vec![source.clone(), source.clone()]),
        Err(AuthoringError::Compilation(
            CatalogCompilationError::Catalog(CatalogError::DuplicateLocalCardId)
        ))
    ));
    let mut invalid = source.clone();
    invalid.oracle_id = "00000000-0000-4000-8000-000000000001".into();
    assert!(matches!(
        compiler.compile(vec![invalid]),
        Err(AuthoringError::ExpectedLocalIdentity)
    ));
    for change in 0..3 {
        let mut invalid = source.clone();
        match change {
            0 => invalid.local_id.as_mut().unwrap().revision = 0,
            1 => invalid.id = Some("00000000-0000-4000-8000-000000000001".into()),
            2 => invalid.oracle_text = Some("Make the moon become a sandwich.".into()),
            _ => unreachable!(),
        }
        assert!(compiler.compile(vec![invalid]).is_err());
    }
    assert_eq!(compiler.compile(Vec::new()).unwrap().bytes, before);
}

#[test]
fn local_validation_cannot_impersonate_official_promotion_or_mismatch_coverage_identity() {
    let compiler = compiler();
    let source = local(1);
    let evidence_card = OracleGrammarCompiler::load()
        .unwrap()
        .compile(&source, &default_ruleset().unwrap())
        .unwrap();
    assert!(matches!(
        draft_evidence(&[evidence_card]),
        Err(vizier_content_magic_compiler::EvidenceError::LocalCard)
    ));
    let mut pack = load_cardpack(&compiler.compile(vec![source]).unwrap().bytes).unwrap();
    let local_index = pack
        .coverage
        .cards
        .iter()
        .position(|card| card.local_id.is_some())
        .unwrap();
    pack.coverage.cards[local_index].status = CoverageStatus::Verified;
    assert!(matches!(
        encode_cardpack(&pack),
        Err(ArtifactError::CoverageMismatch)
    ));
    pack.coverage.cards[local_index].status = CoverageStatus::LocalValidated;
    pack.coverage.cards[local_index]
        .local_id
        .as_mut()
        .unwrap()
        .revision += 1;
    assert!(matches!(
        encode_cardpack(&pack),
        Err(ArtifactError::CoverageMismatch)
    ));
}

#[test]
fn authored_spell_executes_and_restores_through_the_normal_engine() {
    let compiler = compiler();
    let source = local(1);
    let result = compiler.compile(vec![source.clone()]).unwrap();
    let pack = CardPack::from_artifact(&result.bytes).unwrap();
    assert_eq!(result.pack_hash, pack.canonical_hash());
    let spell = pack
        .catalog()
        .id_for_local(source.local_id.as_ref().unwrap())
        .unwrap();
    let forest = pack.id_for_name("Forest").unwrap();
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([41; 16]),
        [41; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(spell, PlayerId(1), ZoneKind::Hand),
                card(forest, PlayerId(1), ZoneKind::Library),
                card(forest, PlayerId(2), ZoneKind::Library),
            ],
        },
    )
    .unwrap();
    let spell_object = engine
        .state()
        .active_objects()
        .find(|(_, object)| {
            object
                .representation
                .card_like()
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == Some(spell)
        })
        .unwrap()
        .0;
    submit(
        &mut engine,
        1,
        PlayerId(1),
        MagicCommand::CastSpell {
            object: spell_object,
        },
    );
    let mut restored =
        MagicEngine::from_serialization_record(pack, engine.serialization_record()).unwrap();
    for sequence in 2..=3 {
        let PriorityState::Window { holder, .. } = engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .priority
        else {
            panic!("priority");
        };
        submit(&mut engine, sequence, holder, MagicCommand::PassPriority);
        submit(&mut restored, sequence, holder, MagicCommand::PassPriority);
    }
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    let context = engine.state().active_flow_context().unwrap();
    let hand = context.location(ZoneKind::Hand, Some(PlayerId(1))).unwrap();
    let graveyard = context
        .location(ZoneKind::Graveyard, Some(PlayerId(1)))
        .unwrap();
    assert!(engine.state().active_objects().any(|(_, object)| {
        object.location == hand
            && object
                .representation
                .card_like()
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == Some(forest)
    }));
    assert!(engine.state().active_objects().any(|(_, object)| {
        object.location == graveyard
            && object
                .representation
                .card_like()
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == Some(spell)
    }));
}

fn submit(engine: &mut MagicEngine, sequence: u64, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(sequence),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn published_preparation_enforces_source_limits_and_links_large_catalogs() {
    let oversize = vec![b' '; MAX_SOURCE_BYTES + 1];
    assert!(matches!(
        PreparedMtgCompiler::prepare_published(Vec::new(), &oversize),
        Err(AuthoringError::Limit)
    ));
    let template: CardSource = serde_json::from_str(FOREST).unwrap();
    let text = (1..=8193)
        .map(|ordinal| {
            let mut source = template.clone();
            source.oracle_id = format!("00000000-0000-4000-8000-{ordinal:012x}");
            source.name = format!("Capacity Forest {ordinal}");
            serde_json::to_string(&source).unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = mark_as_published(&live_pack(&text));
    let compiler = PreparedMtgCompiler::prepare_published(bytes.clone(), text.as_bytes()).unwrap();
    let source = local(1);
    let result = compiler.compile(vec![source.clone()]).unwrap();
    let pack = load_cardpack(&result.bytes).unwrap();
    let id = pack
        .catalog
        .id_for_local(source.local_id.as_ref().unwrap())
        .unwrap();
    let report = vizier_content_magic::RulesTextRenderer::new(
        &pack.catalog,
        vizier_content_magic::ReminderPolicy::None,
    )
    .render_card(id);
    assert!(report.is_complete());
    assert_eq!(report.plain_text(&pack.catalog).unwrap(), "Draw a card.");
    assert_eq!(result.base_hash, compiler.base_hash());
    assert_eq!(
        result.base_hash,
        CardPack::from_artifact(&bytes).unwrap().canonical_hash()
    );
    assert_eq!(compiler.compile(Vec::new()).unwrap().bytes, bytes);
}

#[test]
fn session_refuses_stale_results_bad_buffers_and_invalid_base_replacement() {
    let mut session = AuthoringSession::default();
    assert!(!session.compile());
    let (bytes, source) = (published_base(), FOREST.as_bytes().to_vec());
    let mut input = bytes.clone();
    input.extend(source);
    assert!(session.allocate(input.len()));
    session.input_mut().copy_from_slice(&input);
    assert!(session.prepare(bytes.len()));
    let input = serde_json::to_vec(&vec![local(1)]).unwrap();
    assert!(session.allocate(input.len()));
    session.input_mut().copy_from_slice(&input);
    assert!(session.compile());
    assert!(!session.artifact().is_empty());
    let metadata: serde_json::Value = serde_json::from_slice(session.output()).unwrap();
    assert_eq!(
        metadata["definitions"][0]["faces"][0]["canonical_text"],
        "Draw a card."
    );
    let mut bad = local(2);
    bad.oracle_text = Some("Make the moon become a sandwich.".into());
    let input = serde_json::to_vec(&vec![bad]).unwrap();
    assert!(session.allocate(input.len()));
    session.input_mut().copy_from_slice(&input);
    assert!(!session.compile());
    assert!(session.artifact().is_empty());
    let metadata: serde_json::Value = serde_json::from_slice(session.output()).unwrap();
    assert_eq!(metadata["ok"], false);
    assert!(!metadata["diagnostics"].as_array().unwrap().is_empty());
    assert!(!session.allocate(super::session::MAX_INPUT_BYTES + 1));
    assert!(session.input_mut().is_empty());
    assert!(session.output().is_empty());
    assert!(!session.prepare(1));
    assert!(session.allocate(2));
    session.input_mut().copy_from_slice(b"[]");
    assert!(!session.compile());
    assert!(session.artifact().is_empty());
}

#[test]
fn local_multi_face_cards_return_canonical_text_for_each_face() {
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "local_id": local(1).local_id,
        "name": "Notebook Insight // Notebook Sage", "layout": "modal_dfc", "keywords": ["Flying"],
        "card_faces": [
            {"name":"Notebook Insight", "type_line":"Sorcery", "mana_cost":"{0}", "oracle_text":"Draw a card."},
            {"name":"Notebook Sage", "type_line":"Creature — Wizard", "mana_cost":"{1}{U}", "oracle_text":"Flying", "power":"2", "toughness":"2"}
        ]
    })).unwrap();
    let result = compiler().compile(vec![source]).unwrap();
    assert_eq!(result.definitions[0].faces.len(), 2);
    assert_eq!(
        result.definitions[0].faces[0].canonical_text,
        "Draw a card."
    );
    assert_eq!(result.definitions[0].faces[1].canonical_text, "Flying");
    assert_ne!(
        result.definitions[0].faces[0].definition,
        result.definitions[0].faces[1].definition
    );
}

#[test]
fn oracle_drafts_derive_printed_keywords_without_a_second_rules_parser() {
    let compiler = compiler();
    for (text, keywords) in [
        ("Flying", vec!["Flying"]),
        ("Flying, vigilance", vec!["Flying", "Vigilance"]),
        ("Ward {2}", vec!["Ward"]),
        ("Enlist", vec!["Enlist"]),
        ("Melee", vec!["Melee"]),
        ("Echo {1}{U}", vec!["Echo"]),
        ("Protection from black and from red", vec!["Protection"]),
        ("Prowess", vec!["Prowess"]),
        ("Target creature gains flying until end of turn.", vec![]),
    ] {
        let mut draft = local(1);
        draft.name = "Notebook Bird".into();
        draft.type_line = Some("Creature — Bird".into());
        draft.power = Some("2".into());
        draft.toughness = Some("2".into());
        draft.oracle_text = Some(text.into());
        let mut explicit = draft.clone();
        explicit.keywords = keywords.into_iter().map(str::to_owned).collect();
        let expected = compiler
            .compile(vec![explicit])
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        let actual = compiler
            .compile_oracle(vec![draft])
            .unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(actual.bytes, expected.bytes, "{text}");
    }
    let mut draft = local(1);
    draft.keywords = vec!["Flying".into()];
    assert!(matches!(
        compiler.compile_oracle(vec![draft]),
        Err(AuthoringError::UnexpectedKeywordMetadata)
    ));
}

#[test]
fn oracle_only_adapter_preserves_the_published_catalog() {
    // The adapter takes one whole artifact, and a release above the artifact
    // limits has none, so this reads a smaller published pack.
    let published = include_bytes!("../../../fixtures/cardpacks/unlimited-playtest.vzc");
    let sources = include_bytes!("../../../fixtures/cards/unlimited-playtest.jsonl");
    let compiler = PreparedMtgCompiler::prepare_published(published.to_vec(), sources).unwrap();
    assert_eq!(
        compiler.compile_oracle(Vec::new()).unwrap().bytes,
        published
    );

    let authored = compiler.compile_oracle(vec![local(1)]).unwrap();
    let pack = load_cardpack(&authored.bytes).unwrap();
    let base = compiler.base.pack.catalog();
    assert!(pack.catalog.extends_without_relinking(base));
    assert_eq!(pack.catalog.cards.len(), base.cards.len() + 1);

    let renderer = vizier_content_magic::RulesTextRenderer::new(
        &pack.catalog,
        vizier_content_magic::ReminderPolicy::None,
    );
    let draft = pack
        .catalog
        .cards
        .iter()
        .find(|card| card.local_id.is_some())
        .unwrap();
    assert_eq!(
        renderer
            .render_card(draft.id)
            .plain_text(&pack.catalog)
            .unwrap(),
        "Draw a card."
    );
}

#[test]
fn fast_cost_fields_are_available_without_a_base_and_clear_stale_artifacts() {
    let mut session = AuthoringSession::default();
    let input = br#""{2}{B}{B}""#;
    assert!(session.allocate(input.len()));
    session.input_mut().copy_from_slice(input);
    assert!(session.parse_cost());
    let output: serde_json::Value = serde_json::from_slice(session.output()).unwrap();
    assert_eq!(
        output["cost"]["symbols"],
        serde_json::json!(["2", "B", "B"])
    );
    assert_eq!(output["cost"]["colors"], serde_json::json!(["B"]));
    session.artifact = vec![1, 2, 3];
    let input = br#""{B}{Y}""#;
    session.input = input.to_vec();
    assert!(!session.parse_cost());
    assert!(session.artifact().is_empty());
    let output: serde_json::Value = serde_json::from_slice(session.output()).unwrap();
    assert_eq!(output["diagnostics"][0]["source_start"], 3);
    assert_eq!(output["diagnostics"][0]["source_end"], 6);
}

#[test]
fn composed_catalog_rebinds_official_and_local_revisions_and_uses_typed_face_colors() {
    let compiler = compiler();
    let mut source = local(1);
    source.type_line = Some("Legendary Creature — Specter".into());
    source.mana_cost = Some("{1}{B}".into());
    source.oracle_text = Some("Devoid\nFlying".into());
    source.power = Some("2".into());
    source.toughness = Some("3".into());
    let authored = compiler.compile_oracle(vec![source.clone()]).unwrap();
    let catalog = load_cardpack(&authored.bytes).unwrap().catalog;
    assert_eq!(authored.references.len(), catalog.cards.len());
    for entry in &authored.references {
        let actual = match &entry.reference {
            CardReference::Oracle { oracle_id } => catalog.id_for_oracle(oracle_id),
            CardReference::Local { local_id } => catalog.id_for_local(local_id),
        };
        assert_eq!(
            Some(entry.definition),
            actual.map(vizier_core::DenseId::index)
        );
    }
    let card = &authored.definitions[0];
    let face = &card.faces[0];
    assert_eq!(face.definition, card.default_face);
    assert_eq!(face.name, "Notebook Insight");
    assert_eq!(face.mana_symbols, ["1", "B"]);
    assert_eq!(face.mana_value, 2);
    assert!(
        face.colors.is_empty(),
        "Devoid's face is colorless despite its cost"
    );
    assert_eq!(card.color_identity, ["B"]);
    assert_eq!(face.supertypes, ["Legendary"]);
    assert_eq!(face.card_types, ["Creature"]);
    assert_eq!(face.subtypes, ["Specter"]);
    assert_eq!(face.power.as_deref(), Some("2"));
    assert_eq!(face.toughness.as_deref(), Some("3"));
    let empty = compiler.compile(Vec::new()).unwrap();
    assert_eq!(empty.references.len(), 1);
    assert!(matches!(
        empty.references[0].reference,
        CardReference::Oracle { .. }
    ));
    source.oracle_text = Some("Flying".into());
    source.color_indicator = Some(vec!["R".into()]);
    source.colors = Some(vec!["R".into()]);
    let indicated = compiler.compile_oracle(vec![source]).unwrap();
    assert_eq!(
        indicated.definitions[0].faces[0].color_indicator,
        Some(vec!["R"])
    );
    assert_eq!(indicated.definitions[0].faces[0].colors, ["R"]);
}

#[test]
fn authored_face_mana_value_uses_the_typed_catalog_cost() {
    let compiler = compiler();
    for (cost, expected) in [("{0}", 0), ("{X}{X}{2}", 2), ("{X}{2/W}{B/P}", 3)] {
        let mut source = local(1);
        source.mana_cost = Some(cost.into());
        let authored = compiler.compile_oracle(vec![source]).unwrap();
        assert_eq!(authored.definitions[0].faces[0].mana_value, expected);
    }
}

#[test]
fn oracle_sacrifice_surveil_requires_canonical_case_and_punctuation() {
    let compiler = compiler();
    let mut source = local(1);
    source.type_line = Some("Creature".into());
    source.power = Some("1".into());
    source.toughness = Some("1".into());
    source.oracle_text = Some("sacrifice a creature: surveil 1".into());
    assert!(matches!(
        compiler.compile_oracle(vec![source.clone()]),
        Err(AuthoringError::Compilation(_))
    ));
    source.oracle_text = Some("Sacrifice a creature: Surveil 1.".into());
    let pack = compiler.compile_oracle(vec![source]).unwrap();
    assert_eq!(
        pack.definitions[0].faces[0].canonical_text,
        "Sacrifice a creature: Surveil 1."
    );
}

#[test]
fn authored_creature_preparation_distinguishes_free_paid_and_unaffordable_costs() {
    use vizier_core::Hash256;
    use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_magic::{
        PaymentOutcomeScope, PaymentPlanningLimits, RecipientPaymentFactsSource, SemanticLocation,
        SemanticRegionHandle, ViewerProjection,
    };
    let compiler = compiler();
    for cost in ["{0}", "{G}", "{G}{G}"] {
        let mut source = local(1);
        source.name = "Workshop Bird".into();
        source.mana_cost = Some(cost.into());
        source.type_line = Some("Creature — Bird".into());
        source.oracle_text = Some("Flying".into());
        source.power = Some("2".into());
        source.toughness = Some("2".into());
        let result = compiler.compile_oracle(vec![source.clone()]).unwrap();
        let pack = CardPack::from_artifact(&result.bytes).unwrap();
        let spell = pack
            .catalog()
            .id_for_local(source.local_id.as_ref().unwrap())
            .unwrap();
        let forest = pack.id_for_name("Forest").unwrap();
        let cards = [
            (spell, 1, ZoneKind::Hand),
            (forest, 1, ZoneKind::Battlefield),
            (forest, 1, ZoneKind::Library),
            (forest, 2, ZoneKind::Library),
        ]
        .into_iter()
        .map(|(definition, player, zone)| PuzzleCard {
            definition,
            owner: PlayerId(player),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([42; 16]),
            [42; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: PlayerId(1),
                rules: pack.ruleset().hash(),
                content: pack.canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 9);
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let prepared = vizier_magic::prepare_recipient_interactions(
            &pack,
            &view
                .recipient()
                .search_request(&RecipientPaymentFactsSource, &[], 1, [5; 32]),
            view.view(),
            PaymentPlanningLimits {
                outcome_scope: PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .unwrap();
        if cost == "{G}{G}" {
            assert!(
                prepared.payments.is_empty(),
                "unaffordable cast must not become ready"
            );
            continue;
        }
        assert_eq!(prepared.payments.len(), 1, "{cost}");
        let offer = prepared.payments.into_iter().next().unwrap();
        assert_eq!(offer.announcement_complete, cost == "{0}", "{cost}");
        assert_eq!(
            offer.report.unwrap().plan.is_some(),
            cost == "{G}",
            "{cost}"
        );
    }
}

#[test]
fn official_and_local_catalog_sections_select_distinct_identity_codecs() {
    let official = published_base();
    let compiler =
        PreparedMtgCompiler::prepare_published(official.clone(), FOREST.as_bytes()).unwrap();
    let authored = compiler.compile(vec![local(1)]).unwrap();
    let [official_version, local_version] =
        [(official.as_slice(), 0), (authored.bytes.as_slice(), 1)].map(|(bytes, local_count)| {
            let mut offset = 12;
            let mut observed = None;
            for _ in 0..u16::from_le_bytes(bytes[10..12].try_into().unwrap()) {
                let tag = u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap());
                if tag == 2 {
                    observed = Some(u16::from_le_bytes(
                        bytes[offset + 2..offset + 4].try_into().unwrap(),
                    ));
                }
                let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
                offset += 40 + usize::try_from(size).unwrap();
            }
            let loaded = load_cardpack(bytes).unwrap();
            assert_eq!(
                loaded
                    .catalog
                    .cards
                    .iter()
                    .filter(|card| card.local_id.is_some())
                    .count(),
                local_count
            );
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            observed.expect("catalog section version")
        });
    assert_ne!(official_version, local_version);
}
#[path = "extension_tests.rs"]
mod extension;
