use super::stage_continuation_tests::advance_until;
use super::*;
use crate::state::PhaseKind;

const SELECTION: &str = "00000000-0000-4000-8000-000000009921";
const BEAR: &str = "00000000-0000-4000-8000-000000009922";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009921","name":"Test Selection","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009922","name":"Test Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

/// Resolves a selection on the caster's own library, ordering the top three
/// cards as offered and then either shuffling or keeping that order.
fn resolve_selection(engine: &mut MagicEngine, next: &mut u64, spell: ObjectId, shuffle: bool) {
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(engine, p1, *next),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("selection target decision");
    };
    let answer = targets
        .choose_single(Target::Player(p1))
        .expect("own library");
    let outcome = engine.submit(player_meta(engine, p1, *next), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next += 1;
    commit_test_command(engine, next, p1, MagicCommand::PassPriority);
    let pending = *next;
    let mut outcome = engine.submit(player_meta(engine, p2, pending), MagicCommand::PassPriority);
    for _ in 0..2 {
        let MagicOutcome::SuspendedObjectChoice(order) = outcome else {
            panic!("library order choice: {outcome:?}");
        };
        let answer = order.choose(order.candidates[0]).expect("offered card");
        outcome = engine.submit(player_meta(engine, p1, pending), answer);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let finish = engine
        .pending_object_choice_decision()
        .expect("shuffle choice after the reorder commits");
    let answer = if shuffle {
        finish.choose(finish.candidates[0]).expect("shuffle")
    } else {
        finish.cancel()
    };
    let outcome = engine.submit(player_meta(engine, p1, pending), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next += 1;
}

fn granted_objects(engine: &MagicEngine, viewer: PlayerId) -> usize {
    engine.state().root_instance().knowledge.viewers[&viewer]
        .object_grants
        .len()
}

fn library_epoch(engine: &MagicEngine, owner: PlayerId) -> u64 {
    let game = engine.state().root_instance();
    game.regions
        .get(game.players[&owner].regions.library)
        .expect("library")
        .identity_epoch
}

fn visible_library(engine: &MagicEngine, viewer: PlayerId) -> usize {
    engine
        .project(viewer)
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
        .expect("library zone")
        .cards
        .len()
}

fn assert_same(restored: &MagicEngine, engine: &MagicEngine) {
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(restored.project(viewer), engine.project(viewer));
    }
    assert_eq!(
        encode_checkpoint_bytes(restored),
        encode_checkpoint_bytes(engine)
    );
}

/// Draws the known top card on the caster's next turn, then resolves a
/// shuffling selection, checking which rights survive each step.
fn continue_after_checkpoint(
    engine: &mut MagicEngine,
    next: &mut u64,
    selection: vizier_content_magic::CardDefId,
) {
    let start = engine.project(PlayerId(1)).turn.ordinal;
    advance_until(engine, next, 2, |turn, holder| {
        turn.ordinal > start
            && turn.active_player == Some(PlayerId(1))
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && holder == Some(PlayerId(1))
    });
    // Leaving the library ends the drawn card's grant; the others remain.
    assert_eq!(granted_objects(engine, PlayerId(1)), 2);
    assert_eq!(visible_library(engine, PlayerId(1)), 2);
    assert_eq!(library_epoch(engine, PlayerId(1)), 1);

    let spell = object(engine, selection, ZoneKind::Hand);
    resolve_selection(engine, next, spell, true);
    // The chosen reorder and the shuffle each rotate the identity epoch, and
    // the shuffle ends every position right in the library.
    assert_eq!(granted_objects(engine, PlayerId(1)), 0);
    assert_eq!(visible_library(engine, PlayerId(1)), 0);
    assert_eq!(library_epoch(engine, PlayerId(1)), 3);
}

#[test]
fn knowledge_rights_continue_from_checkpoint_bytes() {
    crate::wire::forecast_tests::forecast_duration_round_trips();
    crate::wire::forecast_tests::forecast_player_views_roundtrip_before_during_and_after_reveal();
    let pack = CardPack::from_json_lines(CARDS).expect("selection pack");
    let selection = pack.id_for_oracle(SELECTION).expect("selection");
    let bear = pack.id_for_oracle(BEAR).expect("bear");
    // Decks are bottom-to-top; each opening hand is the top two cards.
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [23; 32],
        pack.clone(),
        [
            (
                PlayerId(1),
                vec![bear, bear, bear, bear, bear, selection, selection],
            ),
            (PlayerId(2), vec![bear; 7]),
        ],
        2,
    )
    .expect("engine");
    let mut next = 1;
    let spell = object(&engine, selection, ZoneKind::Hand);
    resolve_selection(&mut engine, &mut next, spell, false);
    // Keeping the chosen order grants the caster the three top positions only.
    assert_eq!(granted_objects(&engine, PlayerId(1)), 3);
    assert_eq!(visible_library(&engine, PlayerId(1)), 3);
    assert_eq!(visible_library(&engine, PlayerId(2)), 0);
    assert_eq!(library_epoch(&engine, PlayerId(1)), 1);

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("knowledge checkpoint");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    assert_same(&restored, &engine);

    let mut restored_next = next;
    continue_after_checkpoint(&mut engine, &mut next, selection);
    continue_after_checkpoint(&mut restored, &mut restored_next, selection);
    assert_same(&restored, &engine);
}
