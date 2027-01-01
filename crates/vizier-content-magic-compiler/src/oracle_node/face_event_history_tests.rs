use super::{CardType, PlayerFact, face_events, history, ir};

fn fact(event: &ir::EventSpec) -> Option<PlayerFact> {
    face_events(event, &ir::HistoryMeasure::Occurrences).map(|(fact, _)| fact)
}

#[test]
fn counts_the_stated_entry_controller_only_with_the_recorded_qualifications() {
    use ir::ObjectFilter as F;

    let down = F::State(ir::ObjectState::FaceDown);
    let players = ir::PlayerSet::One(ir::PlayerRef::Acting);
    let controlled = F::ControlledBy(players.clone());
    let entrance = |from, parts| ir::EventSpec::ZoneChange {
        from,
        to: ir::EventZone::Battlefield,
        objects: F::AllOf(parts),
    };
    let event = entrance(None, vec![down.clone(), controlled.clone()]);
    assert_eq!(fact(&event), Some(PlayerFact::FaceDownEntries));
    assert!(matches!(
        face_events(&event, &ir::HistoryMeasure::Occurrences),
        Some((_, ir::PlayerSet::One(ir::PlayerRef::Acting)))
    ));
    assert!(face_events(&event, &ir::HistoryMeasure::TotalAmount).is_none());
    assert!(
        history(
            &event,
            &ir::HistoryMeasure::Occurrences,
            &ir::HistoryWindow::LastTurn
        )
        .is_none()
    );
    assert!(
        fact(&entrance(
            Some(ir::EventZone::Hand),
            vec![controlled.clone(), down.clone()]
        ))
        .is_none()
    );
    assert!(fact(&entrance(None, vec![down.clone(), F::OwnedBy(players)])).is_none());
    assert!(fact(&entrance(None, vec![controlled, down, F::Token])).is_none());
}

#[test]
fn the_turn_up_actor_count_cannot_answer_a_filtered_subset() {
    use ir::ObjectFilter as F;

    let turned = |objects| ir::EventSpec::Player {
        event: ir::PlayerEvent::TurnsFaceUp,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects: Some(objects),
    };
    let all = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
    let event = turned(F::AnyOf(all.into_iter().map(F::CardType).collect()));
    assert_eq!(fact(&event), Some(PlayerFact::PermanentsTurnedFaceUp));
    assert!(fact(&turned(F::CardType(CardType::Creature))).is_none());
    assert!(
        history(
            &event,
            &ir::HistoryMeasure::Occurrences,
            &ir::HistoryWindow::ThisGame
        )
        .is_none()
    );
}
