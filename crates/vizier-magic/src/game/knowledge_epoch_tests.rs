use super::*;
use crate::state::{
    Duration, KnowledgeGrantId, KnowledgeMask, RegionKnowledgeGrant, RuleTag, RulesSource,
    Timestamp,
};

const SELECTION: &str = "00000000-0000-4000-8000-000000009921";
const BEAR: &str = "00000000-0000-4000-8000-000000009922";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009921","name":"Test Selection","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009922","name":"Test Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("selection pack");
    let selection = pack.id_for_oracle(SELECTION).expect("selection");
    let bear = pack.id_for_oracle(BEAR).expect("bear");
    // Decks are bottom-to-top; each opening hand is the top two cards.
    MagicEngine::new_with_opening_hands(
        MatchId(*b"knowledge-epoch1"),
        [23; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![bear, bear, bear, bear, selection, selection],
            ),
            (PlayerId(2), vec![bear; 6]),
        ],
        2,
    )
    .expect("engine")
}

/// Resolves one selection on the caster's own library, ordering the top three
/// cards as offered and then either shuffling or keeping that order.
fn resolve_selection(engine: &mut MagicEngine, command: &mut u64, shuffle: bool) {
    let spell = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, SELECTION);
    cast_target(
        engine,
        PlayerId(1),
        command,
        spell,
        Target::Player(PlayerId(1)),
    );
    pass(engine, PlayerId(1), command);
    let pending = *command;
    let mut outcome = engine.submit(
        meta(engine, PlayerId(2), pending),
        MagicCommand::PassPriority,
    );
    for _ in 0..2 {
        let MagicOutcome::SuspendedObjectChoice(order) = outcome else {
            panic!("library order choice: {outcome:?}");
        };
        let answer = order.choose(order.candidates[0]).expect("offered card");
        outcome = engine.submit(meta(engine, PlayerId(1), pending), answer);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let finish = engine
        .pending_object_choice_decision()
        .expect("shuffle choice");
    let answer = if shuffle {
        finish.choose(finish.candidates[0]).expect("shuffle")
    } else {
        finish.cancel()
    };
    committed(&engine.submit(meta(engine, PlayerId(1), pending), answer));
    *command += 1;
}

fn library_epoch(engine: &MagicEngine, player: PlayerId) -> u64 {
    let game = engine.active_game();
    game.regions
        .get(game.players[&player].regions.library)
        .expect("library")
        .identity_epoch
}

fn visible_library(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> usize {
    engine
        .project(viewer)
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
        .expect("library zone")
        .cards
        .len()
}

#[test]
fn region_identity_rotation_revokes_region_grants() {
    let mut engine = engine();
    let game = engine.state.root_game;
    let library = engine.active_game().players[&PlayerId(1)].regions.library;
    let epoch = library_epoch(&engine, PlayerId(1));
    engine
        .state
        .instances
        .get_mut(game)
        .expect("root game")
        .knowledge
        .viewers
        .get_mut(&PlayerId(2))
        .expect("viewer")
        .region_grants
        .push(RegionKnowledgeGrant {
            id: KnowledgeGrantId(1_000),
            game,
            region: library,
            container: None,
            identity_epoch: epoch,
            facts: KnowledgeMask::ALL,
            source: RulesSource::Rule(RuleTag(1)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        });
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    assert_eq!(visible_library(&engine, PlayerId(2), PlayerId(1)), 4);

    let mut command = 1;
    resolve_selection(&mut engine, &mut command, true);

    // Reordering and shuffling each rotate the library identity.
    assert_eq!(library_epoch(&engine, PlayerId(1)), epoch + 2);
    assert!(
        engine.active_game().knowledge.viewers[&PlayerId(2)]
            .region_grants
            .is_empty()
    );
    assert_eq!(visible_library(&engine, PlayerId(2), PlayerId(1)), 0);
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore after identity rotation");
    assert_eq!(restored.state, engine.state);
}
