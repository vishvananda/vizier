//! A secret library choice must not disclose its original index through memory.
use super::*;
use crate::state::{EventTransaction, ObjectRole, RegionPlacement, ZoneChangeRequest};

fn reveal_library(game: &mut MagicEngine, source: &mut RecipientKnowledgePublisher) {
    reveal_zone(game, source, ZoneKind::Library);
}

pub(in crate::game) fn reveal_zone(
    game: &mut MagicEngine,
    source: &mut RecipientKnowledgePublisher,
    zone: ZoneKind,
) {
    let grants = game
        .objects_in(game.location(zone, Some(PlayerId(1))))
        .iter()
        .enumerate()
        .map(|(index, object)| ObjectKnowledgeGrant {
            id: KnowledgeGrantId(index as u64 + 100),
            game: game.state.active_game_id(),
            object: *object,
            facts: KnowledgeMask::ALL,
            source: RulesSource::Rule(RuleTag(504)),
            created_at: game.state.next_timestamp,
            duration: Duration::Permanent,
        })
        .collect();
    commit(
        game,
        MagicEventKind::ObjectKnowledgeGranted {
            observation: None,
            game: game.state.active_game_id(),
            viewer: PlayerId(2),
            grants,
        },
    );
    source.capture_to(game).unwrap();
}

fn checkpoint(
    game: &MagicEngine,
    source: &RecipientKnowledgePublisher,
) -> crate::RecipientCheckpoint {
    game.recipient_checkpoint(
        PlayerId(2),
        *remembered(source).cursor(),
        RecipientKnowledgePublisher::location,
    )
    .unwrap()
    .with_knowledge(remembered(source))
    .unwrap()
}

fn choose_and_shuffle(game: &mut MagicEngine, index: usize) {
    let selected = game.objects_in(game.location(ZoneKind::Library, Some(PlayerId(1))))[index];
    let movement = game
        .zone_batch(&[ZoneChangeRequest::move_to(
            selected,
            game.state.active_game_id(),
            game.location(ZoneKind::Hand, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let mut scratch = game.clone();
    let mut events = Vec::new();
    let mut transaction = EventTransaction::new(&mut scratch.state, 4);
    crate::game::opening_hands::stage(
        &mut transaction,
        &mut events,
        MagicEventKind::ZoneChanged(movement),
        RuleTag(504),
    )
    .unwrap();
    transaction.persist_slice();
    events.push(crate::game::shuffle::library_event(&scratch.state, PlayerId(1)).unwrap());
    let meta = MagicCommandMeta {
        match_id: game.match_id(),
        command_id: ClientCommandId(game.state.revision.0 + 1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: game.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = game.commit(meta, RulesSource::Rule(RuleTag(504)), events);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

#[test]
fn secret_search_after_a_reveal_does_not_identify_the_chosen_card() {
    let mut base = engine(&["9971", "9972"], 0);
    let mut source = RecipientKnowledgePublisher::new(&base).unwrap();
    reveal_library(&mut base, &mut source);
    assert_eq!(
        remembered(&source)
            .library(PlayerId(1))
            .unwrap()
            .record()
            .positions
            .len(),
        2
    );
    let mut first = base.clone();
    let mut second = base;
    choose_and_shuffle(&mut first, 0);
    choose_and_shuffle(&mut second, 1);
    let mut other = source.clone();
    source.capture_to(&first).unwrap();
    other.capture_to(&second).unwrap();
    assert_eq!(remembered(&source), remembered(&other));
    assert_eq!(checkpoint(&first, &source), checkpoint(&second, &other));
    assert_ne!(source.knowledge(PlayerId(1)), other.knowledge(PlayerId(1)));
    assert_eq!(remembered(&restored(&first, &source)), remembered(&source));
    let memory = remembered(&source);
    assert!(
        memory
            .hand(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .is_empty()
    );
    assert_eq!(memory.library(PlayerId(1)).unwrap().record().withdrawn, 1);
    assert_eq!(
        memory.library(PlayerId(1)).unwrap().record().minimum.len(),
        2
    );
}

fn move_in_order(game: &mut MagicEngine, from: ZoneKind, to: ZoneKind, order: &[usize]) {
    let objects = game.objects_in(game.location(from, Some(PlayerId(1))));
    let requests = order
        .iter()
        .map(|index| {
            ZoneChangeRequest::move_to(
                objects[*index],
                game.state.active_game_id(),
                game.location(to, Some(PlayerId(1))),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    let movement = game.zone_batch(&requests).unwrap();
    commit(game, MagicEventKind::ZoneChanged(movement));
}

#[test]
fn secret_order_of_public_returns_is_not_in_the_knowledge_cursor() {
    let mut base = engine(&["9971", "9972", "9971", "9972"], 2);
    move_in_order(&mut base, ZoneKind::Hand, ZoneKind::Graveyard, &[0, 1]);
    let mut source = RecipientKnowledgePublisher::new(&base).unwrap();
    let mut first = base.clone();
    let mut second = base;
    move_in_order(&mut first, ZoneKind::Graveyard, ZoneKind::Library, &[0, 1]);
    move_in_order(&mut second, ZoneKind::Graveyard, ZoneKind::Library, &[1, 0]);
    assert_ne!(truth(&first), truth(&second));
    let mut other = source.clone();
    source.capture_to(&first).unwrap();
    other.capture_to(&second).unwrap();
    assert_eq!(remembered(&source), remembered(&other));
    assert_eq!(checkpoint(&first, &source), checkpoint(&second, &other));
    let memory = remembered(&source);
    let library = memory.library(PlayerId(1)).unwrap().record();
    assert!(library.positions.is_empty());
    assert_eq!(library.minimum.values().sum::<u32>(), 2);
    assert_eq!(library.count, 4);
    assert_eq!(memory.hand(PlayerId(1)).unwrap().record().count, 0);
}

#[test]
fn unordered_multiple_selections_have_canonical_withdrawal_entry_groups() {
    let base = engine(&["9971", "9972", "9971"], 0);
    let mut first = base.clone();
    let mut second = base;
    move_in_order(&mut first, ZoneKind::Library, ZoneKind::Hand, &[0, 1]);
    move_in_order(&mut second, ZoneKind::Library, ZoneKind::Hand, &[1, 0]);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let batch = first.batches().last().unwrap();
        let other = second.batches().last().unwrap();
        assert_eq!(
            first.recipient_knowledge_batch(viewer, batch).unwrap(),
            second.recipient_knowledge_batch(viewer, other).unwrap(),
        );
    }
}
