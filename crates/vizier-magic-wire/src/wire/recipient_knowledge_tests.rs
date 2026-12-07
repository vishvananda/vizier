use super::*;
use vizier_core::{ActorId, ClientCommandId, MatchId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationHeader};
use vizier_magic::state::{StepKind, ZoneKind};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009931","name":"Codec Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009932","name":"Codec Elk","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elk","oracle_text":"","power":"3","toughness":"3"}"#,
);

fn location(player: PlayerId, kind: ZoneKind) -> Option<SemanticLocation> {
    let offset = match kind {
        ZoneKind::Library => 1,
        ZoneKind::Hand => 2,
        _ => return None,
    };
    Some(SemanticLocation {
        region: SemanticRegionHandle(u64::from(player.0) * 10 + offset),
        container: None,
    })
}

/// A game through the first player's first draw, as the second player knows it.
fn played() -> (CardPack, RecipientKnowledge) {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let card = |suffix| {
        pack.id_for_oracle(&format!("00000000-0000-4000-8000-{suffix:0>12}"))
            .expect("card")
    };
    let deck = [9931, 9932, 9931, 9932, 9931, 9932, 9931, 9932].map(card);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([4; 16]),
        [5; 32],
        pack.clone(),
        [(PlayerId(1), deck.to_vec()), (PlayerId(2), deck.to_vec())],
        2,
    )
    .expect("engine");
    let scope = StreamScope {
        session: [9; 16],
        recipient: PlayerId(2),
        rules: pack.ruleset().hash(),
        content: pack.canonical_hash(),
        schema: CURSOR_SCHEMA,
    };
    let head = Position {
        sequence: 0,
        digest: Hash256::ZERO,
    };
    let cursor = ObservationCursor::new(scope, head).expect("cursor");
    let mut knowledge = engine
        .recipient_knowledge_export(PlayerId(2), cursor, location)
        .expect("export");
    let mut command = 1;
    let mut processed = engine.batches().len();
    while engine.project(PlayerId(1)).turn.ordinal < 4 {
        let view = engine.project(PlayerId(1));
        let active = view.turn.active_player.expect("active");
        let (player, action) = match (view.priority.holder, view.turn.step) {
            (Some(holder), _) => (holder, MagicCommand::PassPriority),
            (None, Some(StepKind::DeclareAttackers)) => (
                active,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: PlayerId(active.0 % 2 + 1),
                    bands: Vec::new(),
                },
            ),
            (None, Some(StepKind::DeclareBlockers)) => (
                PlayerId(active.0 % 2 + 1),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            ),
            (None, step) => panic!("unexpected step {step:?}"),
        };
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(100 + u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, action),
            MagicOutcome::Committed(_)
        ));
        command += 1;
        for batch in &engine.batches()[processed..] {
            let records = engine
                .recipient_knowledge_batch(PlayerId(2), batch)
                .expect("records");
            let header =
                ObservationHeader::for_payload(scope, knowledge.cursor().record().head, &records)
                    .expect("header");
            assert_eq!(knowledge.apply_batch(header, &records), Ok(true));
        }
        processed = engine.batches().len();
    }
    (pack, knowledge)
}

#[test]
fn knowledge_checkpoints_round_trip_canonically() {
    let (pack, knowledge) = played();
    // The opponent's draw left an allowance and a hand card from the library.
    let library = knowledge.library(PlayerId(1)).expect("library").record();
    assert!(library.withdrawn > 0);
    let (.., lineage) = knowledge
        .zones()
        .find(|(player, ..)| *player == PlayerId(1))
        .expect("opponent");
    assert!(lineage.origins().contains_key(&Some(library.location)));
    let own = knowledge.hand(PlayerId(2)).expect("hand").record();
    assert_eq!(own.minimum.values().sum::<u32>(), own.count);
    // Exported before the first batch, the stream remembers everything.
    assert_eq!(knowledge.memory(), MemoryCompleteness::Complete);

    let bytes = encode_recipient_knowledge(&knowledge);
    let restored = decode_recipient_knowledge(&bytes, &pack).expect("decode");
    assert_eq!(restored, knowledge);
    assert_eq!(encode_recipient_knowledge(&restored), bytes);
}

fn checkpoint(knowledge: &RecipientKnowledge) -> wire::KnowledgeCheckpoint {
    wire::KnowledgeCheckpoint::decode(encode_recipient_knowledge(knowledge).as_slice())
        .expect("message")
}

fn scope(value: &mut wire::KnowledgeCheckpoint) -> &mut wire::StreamScope {
    value.cursor.as_mut().unwrap().scope.as_mut().unwrap()
}

fn decode(
    message: &wire::KnowledgeCheckpoint,
    pack: &CardPack,
) -> Result<RecipientKnowledge, RecipientKnowledgeCodecError> {
    decode_recipient_knowledge(&message.encode_to_vec(), pack)
}

#[test]
fn knowledge_checkpoints_reject_other_content_and_non_canonical_fields() {
    use RecipientKnowledgeCodecError as Error;
    let (pack, knowledge) = played();
    let pack = &pack;
    let message = checkpoint(&knowledge);
    assert_eq!(
        decode_recipient_knowledge(&[0xff; 3], pack),
        Err(Error::Malformed)
    );
    assert_eq!(
        decode_recipient_knowledge(&vec![0; MAXIMUM_RECIPIENT_KNOWLEDGE_BYTES + 1], pack),
        Err(Error::TooLarge)
    );
    let rejects = |edit: &dyn Fn(&mut wire::KnowledgeCheckpoint), error| {
        let mut invalid = message.clone();
        edit(&mut invalid);
        assert_eq!(decode(&invalid, pack), Err(error));
    };
    rejects(&|value| value.schema_version = 2, Error::UnsupportedVersion);
    rejects(&|value| value.cursor = None, Error::MissingField("cursor"));
    rejects(&|value| scope(value).content = vec![1; 32], Error::Content);
    rejects(
        &|value| scope(value).session = vec![0; 16],
        Error::Cursor(CursorError::InvalidSession),
    );
    rejects(
        &|value| value.players.reverse(),
        Error::InvalidField("players.player"),
    );
    rejects(
        &|value| value.players.retain(|player| player.player != 2),
        Error::InvalidField("cursor.scope.recipient"),
    );
    rejects(
        &|value| value.players[1].hand.as_mut().unwrap().minimum[0].definition = 99,
        Error::InvalidField("definition"),
    );
    rejects(
        &|value| value.players[1].hand.as_mut().unwrap().count = 0,
        Error::Knowledge(KnowledgeError::Contradiction),
    );
    rejects(
        &|value| {
            let library = value.players[0].library.as_mut().unwrap();
            library.location.as_mut().unwrap().region = 0;
        },
        Error::InvalidField("location"),
    );
    rejects(&|value| value.memory = 0, Error::InvalidField("memory"));
    rejects(
        &|value| value.accumulated_from = 1,
        Error::InvalidField("memory"),
    );
    rejects(
        &|value| {
            value.memory = wire::MemoryCompleteness::Accumulated as i32;
            value.accumulated_from = u64::MAX;
        },
        Error::Knowledge(KnowledgeError::Contradiction),
    );
    // A hand origin that names no player's library is not a lineage the
    // reducer could have recorded.
    let mut foreign = message.clone();
    foreign.players[0].hand_origins.push(wire::Origin {
        library: Some(wire::Location {
            region: 999,
            container: None,
        }),
        count: 1,
    });
    assert_eq!(
        decode(&foreign, pack),
        Err(Error::Knowledge(KnowledgeError::ScopeMismatch))
    );
    let other =
        CardPack::from_json_lines(&CARDS.replace("Codec Elk", "Codec Moose")).expect("other pack");
    assert_eq!(decode(&message, &other), Err(Error::Content));
}
