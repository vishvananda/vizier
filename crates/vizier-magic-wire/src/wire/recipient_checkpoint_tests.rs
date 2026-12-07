use super::*;
use crate::wire::recipient_test_games::{OTHER, decklists, game, pack, step};
use vizier_core::{ActorId, ClientCommandId, Hash256};
use vizier_magic::bot_search::SearchLimits;
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    MagicEngine, MagicOutcome, SemanticLocation, SemanticRegionHandle, semantic_belief_search,
};

fn location(player: PlayerId, kind: ZoneKind) -> SemanticLocation {
    SemanticLocation {
        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
        container: None,
    }
}

fn checkpoint(pack: &CardPack, engine: &MagicEngine, viewer: PlayerId) -> RecipientCheckpoint {
    let scope = StreamScope {
        session: [7; 16],
        recipient: viewer,
        rules: pack.ruleset().hash(),
        content: pack.canonical_hash(),
        schema: CURSOR_SCHEMA,
    };
    let head = Position {
        sequence: 0,
        digest: Hash256::ZERO,
    };
    let cursor = ObservationCursor::new(scope, head).expect("cursor");
    engine
        .recipient_checkpoint(viewer, cursor, |player, kind| Some(location(player, kind)))
        .expect("checkpoint")
}

/// A game some way in, stopped at a stable decision.
fn played(pack: &CardPack) -> MagicEngine {
    let mut engine = game(pack, 2);
    let mut state = 17;
    for index in 0..300 {
        let actor = engine.semantic_actor();
        let stable = !engine
            .semantic_reference_graph(actor)
            .expect("graph")
            .pending;
        if index >= 60 && stable {
            return engine;
        }
        assert!(step(&mut engine, &mut state, 3_000 + index), "game ended");
    }
    panic!("no stable decision");
}

fn message(checkpoint: &RecipientCheckpoint) -> wire::RecipientCheckpoint {
    let bytes = encode_recipient_checkpoint(checkpoint).expect("encode");
    wire::RecipientCheckpoint::decode(&*bytes).expect("message")
}

fn rejection(
    pack: &CardPack,
    message: &wire::RecipientCheckpoint,
    capabilities: &RecipientCapabilities,
) -> RecipientCheckpointCodecError {
    decode_recipient_checkpoint(&message.encode_to_vec(), pack, capabilities).expect_err("rejected")
}

#[test]
fn fresh_checkpoints_round_trip_and_resume_search_without_the_game() {
    let pack = pack();
    let mut engine = played(&pack);
    let current = RecipientCapabilities::current();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let checkpoint = checkpoint(&pack, &engine, viewer);
        let bytes = encode_recipient_checkpoint(&checkpoint).expect("encode");
        let decoded = decode_recipient_checkpoint(&bytes, &pack, &current).expect("decode");
        assert_eq!(decoded, checkpoint);
        assert_eq!(
            encode_recipient_checkpoint(&decoded).expect("encode"),
            bytes
        );
    }
    // The acting recipient searches from its checkpoint's bytes alone, and
    // the live game accepts the action it chose.
    let actor = engine.semantic_actor();
    let bytes = encode_recipient_checkpoint(&checkpoint(&pack, &engine, actor)).expect("encode");
    let restored = decode_recipient_checkpoint(&bytes, &pack, &current).expect("decode");
    let decks = decklists(&pack);
    let report = semantic_belief_search(
        &pack,
        &restored.search_request(&decks, &[], 2, [3; 32]),
        SearchLimits {
            max_depth: 1,
            max_nodes: 200,
            ..SearchLimits::default()
        },
    )
    .expect("search");
    let decision = report.action.expect("decision");
    for (offset, step) in decision.steps.iter().enumerate() {
        let (meta, command) = engine
            .semantic_dispatch(
                step,
                ActorId(u64::from(actor.0)),
                ClientCommandId(9_000 + offset as u64),
            )
            .expect("dispatch");
        assert!(!matches!(
            engine.submit(meta, command),
            MagicOutcome::Rejected(_)
        ));
    }
}

#[test]
fn importers_refuse_absent_unsupported_and_unknown_families() {
    use RecipientCheckpointCodecError as Error;
    use RecipientFamily::{HiddenRights, Knowledge, ReferenceGraph};
    let pack = pack();
    let message = message(&checkpoint(&pack, &played(&pack), PlayerId(1)));
    let current = RecipientCapabilities::current();
    assert_eq!(
        rejection(&pack, &message, &current.clone().without(ReferenceGraph)),
        Error::UnsupportedFamily(ReferenceGraph)
    );
    assert_eq!(
        rejection(&pack, &message, &current.clone().with(Knowledge, 2)),
        Error::UnsupportedFamily(Knowledge)
    );
    let mut absent = message.clone();
    absent.families.pop();
    absent.header.as_mut().expect("header").capabilities.pop();
    assert_eq!(
        rejection(&pack, &absent, &current),
        Error::MissingFamily(HiddenRights)
    );
    let mut unpaired = message.clone();
    unpaired.families.pop();
    assert_eq!(
        rejection(&pack, &unpaired, &current),
        Error::InvalidField("families")
    );
    let mut unordered = message.clone();
    unordered.families.swap(0, 1);
    unordered
        .header
        .as_mut()
        .expect("header")
        .capabilities
        .swap(0, 1);
    assert_eq!(
        rejection(&pack, &unordered, &current),
        Error::InvalidField("header.capabilities")
    );
    let mut unknown = message.clone();
    unknown.header.as_mut().expect("header").capabilities[2].family = 9;
    assert_eq!(rejection(&pack, &unknown, &current), Error::UnknownFamily);
    // A family whose own encoding is another version than the header says.
    let mut shape = message;
    let mut rights = wire::HiddenRights::decode(&*shape.families[2]).expect("rights");
    rights.schema_version += 1;
    shape.families[2] = rights.encode_to_vec();
    assert_eq!(
        rejection(&pack, &shape, &current),
        Error::UnsupportedFamily(HiddenRights)
    );
}

#[test]
fn envelopes_reject_other_versions_scopes_and_disagreeing_parts() {
    use RecipientCheckpointCodecError as Error;
    let pack = pack();
    let engine = played(&pack);
    let message = message(&checkpoint(&pack, &engine, PlayerId(1)));
    let current = RecipientCapabilities::current();
    let mut version = message.clone();
    version.header.as_mut().expect("header").envelope_version += 1;
    assert_eq!(
        rejection(&pack, &version, &current),
        Error::UnsupportedVersion
    );
    let foreign = CardPack::from_json_lines(OTHER).expect("pack");
    assert_eq!(rejection(&foreign, &message, &current), Error::Content);
    let mut session = message.clone();
    session
        .header
        .as_mut()
        .and_then(|header| header.scope.as_mut())
        .expect("scope")
        .session[0] ^= 1;
    assert_eq!(
        rejection(&pack, &session, &current),
        Error::InvalidField("header.scope")
    );
    let mut headless = message.clone();
    headless.header = None;
    assert_eq!(
        rejection(&pack, &headless, &current),
        Error::MissingField("header")
    );
    // The other recipient's graph under this recipient's knowledge.
    let mut swapped = message;
    swapped.families[1] =
        self::message(&checkpoint(&pack, &engine, PlayerId(2))).families[1].clone();
    assert_eq!(
        rejection(&pack, &swapped, &current),
        Error::Checkpoint(RecipientCheckpointError::Recipient)
    );
    assert_eq!(
        decode_recipient_checkpoint(
            &vec![0; MAXIMUM_RECIPIENT_CHECKPOINT_BYTES + 1],
            &pack,
            &current
        )
        .expect_err("oversized"),
        Error::TooLarge
    );
    assert_eq!(
        decode_recipient_checkpoint(&[0xff], &pack, &current).expect_err("malformed"),
        Error::Malformed
    );
}

/// No card in these decks grants a hidden right, so rights join a real
/// checkpoint to cover their codec and their fit to the knowledge's zones.
#[test]
fn rights_round_trip_and_must_fit_their_zones() {
    use RecipientCheckpointCodecError as Error;
    let pack = pack();
    let real = checkpoint(&pack, &played(&pack), PlayerId(1));
    let card = decklists(&pack)[&PlayerId(2)][0];
    let with = |rights: BTreeMap<PlayerId, SemanticHiddenRights>| {
        RecipientCheckpoint::new(real.knowledge().clone(), real.graph().clone(), rights)
    };
    let mut rights = real.rights().clone();
    let opponent = rights.get_mut(&PlayerId(2)).expect("opponent");
    opponent.library_positions.insert(0, card);
    opponent.library_members.insert(card, 1);
    opponent.hand_members.insert(card, 1);
    let granted = with(rights.clone()).expect("fits");
    let bytes = encode_recipient_checkpoint(&granted).expect("encode");
    assert_eq!(
        decode_recipient_checkpoint(&bytes, &pack, &RecipientCapabilities::current())
            .expect("decode"),
        granted
    );

    let mut beyond = rights.clone();
    beyond
        .get_mut(&PlayerId(2))
        .expect("opponent")
        .library_positions
        .insert(1_000, card);
    assert_eq!(with(beyond), Err(RecipientCheckpointError::Rights));
    let mut own = rights.clone();
    own.get_mut(&PlayerId(1))
        .expect("recipient")
        .hand_members
        .insert(card, 1);
    assert_eq!(with(own), Err(RecipientCheckpointError::Rights));
    let mut zero = rights.clone();
    zero.get_mut(&PlayerId(2))
        .expect("opponent")
        .library_members
        .insert(card, 0);
    assert_eq!(with(zero), Err(RecipientCheckpointError::Rights));
    let mut missing = rights;
    missing.remove(&PlayerId(2));
    assert_eq!(with(missing), Err(RecipientCheckpointError::Players));

    let mut message = message(&granted);
    let current = RecipientCapabilities::current();
    let decoded = wire::HiddenRights::decode(&*message.families[2]).expect("rights");
    let mut reordered = decoded.clone();
    reordered.players.reverse();
    message.families[2] = reordered.encode_to_vec();
    assert_eq!(
        rejection(&pack, &message, &current),
        Error::InvalidField("rights.player")
    );
    let mut unknown = decoded;
    unknown.players[1].hand_members[0].definition = u32::MAX;
    message.families[2] = unknown.encode_to_vec();
    assert_eq!(
        rejection(&pack, &message, &current),
        Error::InvalidField("definition")
    );
}
