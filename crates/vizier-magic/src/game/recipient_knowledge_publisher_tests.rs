use super::*;
use crate::recipient::knowledge_batch::{MemoryCompleteness, RecipientKnowledge};
use crate::state::{Duration, KnowledgeGrantId, KnowledgeMask, ObjectKnowledgeGrant};
use crate::{KnowledgeSourceError, RecipientKnowledgePublisher};

#[path = "recipient_hidden_allocation_tests.rs"]
mod allocation;
#[path = "recipient_knowledge_privacy_tests.rs"]
pub(super) mod privacy;

fn grant(engine: &MagicEngine, zone: ZoneKind, duration: Duration) -> MagicEventKind {
    let object = *engine
        .objects_in(engine.location(zone, Some(PlayerId(1))))
        .last()
        .unwrap();
    MagicEventKind::ObjectKnowledgeGranted {
        observation: None,
        game: engine.state.active_game_id(),
        viewer: PlayerId(2),
        grants: vec![ObjectKnowledgeGrant {
            id: KnowledgeGrantId(engine.state.next_event.0 + 1),
            game: engine.state.active_game_id(),
            object,
            facts: KnowledgeMask::ALL,
            source: RulesSource::Rule(RuleTag(504)),
            created_at: engine.state.next_timestamp,
            duration,
        }],
    }
}

fn remembered(source: &RecipientKnowledgePublisher) -> RecipientKnowledge {
    source.knowledge(PlayerId(2)).unwrap().clone()
}

fn restored(
    engine: &MagicEngine,
    source: &RecipientKnowledgePublisher,
) -> RecipientKnowledgePublisher {
    RecipientKnowledgePublisher::restore(engine, source.folds().cloned()).unwrap()
}

#[test]
fn match_memory_retains_membership_across_shuffle_and_compact_restore() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 0);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    assert_eq!(remembered(&source).memory(), MemoryCompleteness::Complete);
    let reveal = grant(&game, ZoneKind::Library, Duration::Permanent);
    commit(&mut game, reveal);
    source.capture_to(&game).unwrap();
    assert_eq!(
        remembered(&source)
            .library(PlayerId(1))
            .unwrap()
            .record()
            .positions
            .len(),
        1
    );
    let shuffled = crate::game::shuffle::library_event(&game.state, PlayerId(1)).unwrap();
    commit(&mut game, shuffled);
    source.capture_to(&game).unwrap();
    let memory = remembered(&source);
    let library = memory.library(PlayerId(1)).unwrap().record();
    assert!(library.positions.is_empty());
    assert_eq!(library.minimum.values().sum::<u32>(), 1);
    assert!(
        memory
            .library(PlayerId(1))
            .unwrap()
            .permits_order(&truth(&game))
    );
    let current = game
        .recipient_knowledge_export(
            PlayerId(2),
            *memory.cursor(),
            RecipientKnowledgePublisher::location,
        )
        .unwrap();
    assert!(
        current
            .library(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .is_empty()
    );
    assert_eq!(remembered(&restored(&game, &source)), memory);
    let mut record = game.serialization_record();
    record.batches.clear();
    record.journal_base_state = Some(record.state.clone());
    let compact = MagicEngine::from_serialization_record(game.card_pack().clone(), record).unwrap();
    let mut resumed = restored(&compact, &source);
    resumed.capture_to(&compact).unwrap();
    assert_eq!(remembered(&resumed), memory);
}

#[test]
fn remembered_top_card_enters_hand_without_a_current_right() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 0);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    let reveal = grant(&game, ZoneKind::Library, Duration::Permanent);
    commit(&mut game, reveal);
    source.capture_to(&game).unwrap();
    let definition = remembered(&source)
        .library(PlayerId(1))
        .unwrap()
        .known_at(0)
        .unwrap();
    draw(&mut game);
    source.capture_to(&game).unwrap();
    let memory = remembered(&source);
    assert_eq!(
        memory
            .hand(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .get(&definition),
        Some(&1)
    );
    let current = game
        .recipient_knowledge_export(
            PlayerId(2),
            *memory.cursor(),
            RecipientKnowledgePublisher::location,
        )
        .unwrap();
    assert!(
        current
            .hand(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .is_empty()
    );
    assert_eq!(remembered(&restored(&game, &source)), memory);
}

/// Lets player two know where the first player's bottom library card is.
fn knows_the_bottom_card(game: &mut MagicEngine, source: &mut RecipientKnowledgePublisher) {
    let bottom = game.objects_in(game.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    let mut reveal = grant(game, ZoneKind::Library, Duration::Permanent);
    let MagicEventKind::ObjectKnowledgeGranted { grants, .. } = &mut reveal else {
        unreachable!("a grant");
    };
    grants[0].object = bottom;
    commit(game, reveal);
    source.capture_to(game).unwrap();
}

fn library_positions(source: &RecipientKnowledgePublisher) -> BTreeMap<u32, CardDefId> {
    let memory = remembered(source);
    let library = memory.library(PlayerId(1)).unwrap().record();
    library.positions.clone()
}

#[test]
fn a_visible_card_keeps_its_place_when_another_leaves_unseen() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 0);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    knows_the_bottom_card(&mut game, &mut source);
    let bottom = truth(&game)[3];
    assert_eq!(library_positions(&source), BTreeMap::from([(3, bottom)]));
    // The move itself names no place, so on its own it drops every position.
    let size = truth(&game).len();
    move_card(
        &mut game,
        ZoneKind::Library,
        size - 1,
        ZoneKind::Graveyard,
        RegionPlacement::Top,
    );
    source.capture_to(&game).unwrap();
    assert_eq!(library_positions(&source), BTreeMap::from([(2, bottom)]));
    assert_eq!(
        remembered(&restored(&game, &source)),
        remembered(&source),
        "the memory covers what player two may still look at"
    );
}

#[test]
fn a_card_put_on_the_bottom_moves_the_known_ones_up() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 0);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    knows_the_bottom_card(&mut game, &mut source);
    let bottom = truth(&game)[3];
    let region = game.active_game().players[&PlayerId(1)].regions.library;
    let state = game.active_game().regions.get(region).expect("library");
    let before = state.loose_objects.to_vec();
    let mut after = before.clone();
    after.rotate_right(1);
    let identity_epoch = state.identity_epoch;
    let reorder = MagicEventKind::RegionReordered(RegionReorderEvent {
        game: game.state.active_game_id(),
        region,
        affected: vec![before[3]],
        before,
        after,
        before_identity_epoch: identity_epoch,
        after_identity_epoch: identity_epoch + 1,
    });
    commit(&mut game, reorder);
    source.capture_to(&game).unwrap();
    let memory = remembered(&source);
    let library = memory.library(PlayerId(1)).unwrap();
    assert!(library.permits_order(&truth(&game)));
    assert_eq!(library_positions(&source), BTreeMap::from([(2, bottom)]));
}

#[test]
fn expired_hand_reveal_in_same_batch_is_retained_at_event_time() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 1);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    let reveal = grant(
        &game,
        ZoneKind::Hand,
        Duration::UntilEvent(vizier_core::EventSeq(game.state.next_event.0 + 1)),
    );
    let meta = MagicCommandMeta {
        match_id: game.match_id(),
        actor: ActorId(1),
        player: PlayerId(1),
        command_id: ClientCommandId(100),
        base_revision: game.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = game.commit(
        meta,
        RulesSource::Rule(RuleTag(504)),
        vec![
            reveal,
            MagicEventKind::LifeChanged {
                game: game.state.active_game_id(),
                player: PlayerId(1),
                before: 20.into(),
                after: 19.into(),
            },
        ],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    source.capture_to(&game).unwrap();
    let memory = remembered(&source);
    assert_eq!(
        memory
            .hand(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .values()
            .sum::<u32>(),
        1
    );
    let current = game
        .recipient_knowledge_export(
            PlayerId(2),
            *memory.cursor(),
            RecipientKnowledgePublisher::location,
        )
        .unwrap();
    assert!(
        current
            .hand(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .is_empty()
    );
    assert!(memory.covers(&current));
}

#[test]
fn empty_payloads_keep_recipient_clock_and_gap_failure_is_atomic() {
    let mut game = engine(&["9971", "9972", "9971", "9972"], 0);
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    let before = source.folds().cloned().collect::<Vec<_>>();
    let changed = MagicEventKind::LifeChanged {
        game: game.state.active_game_id(),
        player: PlayerId(1),
        before: 20.into(),
        after: 19.into(),
    };
    commit(&mut game, changed);
    source.capture_to(&game).unwrap();
    assert_eq!(source.folds().cloned().collect::<Vec<_>>(), before);
    draw(&mut game);
    let mut record = game.serialization_record();
    record.batches.clear();
    record.journal_base_state = Some(record.state.clone());
    let compact = MagicEngine::from_serialization_record(game.card_pack().clone(), record).unwrap();
    assert_eq!(
        source.capture_to(&compact),
        Err(KnowledgeSourceError::Position)
    );
    assert_eq!(source.folds().cloned().collect::<Vec<_>>(), before);
    source.capture_to(&game).unwrap();
    assert_ne!(source.folds().cloned().collect::<Vec<_>>(), before);
    assert_eq!(
        remembered(&RecipientKnowledgePublisher::new(&compact).unwrap()).memory(),
        MemoryCompleteness::Absent
    );
}

#[test]
fn hidden_twins_publish_identical_opponent_memory_without_private_native_counts() {
    let mut first = engine(&["9971", "9972", "9971", "9972"], 0);
    let mut second = engine(&["9972", "9971", "9972", "9971"], 0);
    let mut a = RecipientKnowledgePublisher::new(&first).unwrap();
    let mut b = RecipientKnowledgePublisher::new(&second).unwrap();
    draw(&mut first);
    draw(&mut second);
    a.capture_to(&first).unwrap();
    b.capture_to(&second).unwrap();
    assert_eq!(remembered(&a), remembered(&b));
    assert_ne!(a.knowledge(PlayerId(1)), b.knowledge(PlayerId(1)));
}
