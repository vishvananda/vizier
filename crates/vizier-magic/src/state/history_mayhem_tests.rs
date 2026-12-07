use super::*;
pub(crate) fn discard_fact_expires_on_departure_or_new_turn_and_never_follows_a_successor() {
    let mut history = RulesHistory::<u32, u32, u32>::default();
    let discarded = HistoryObservation {
        flow: 1,
        turn: 1,
        kind: HistoryObservationKind::CardDiscarded {
            player: vizier_core::PlayerId(1),
            card: 10,
        },
    };
    history.observe(&discarded).unwrap();
    assert_eq!(history.facts.len(), 1);
    assert!(history.at_turn(&1, &2).facts.is_empty());
    assert!(
        history.facts[0]
            .map_known(|_| None::<u32>, |x| Some(*x), |x| Some(*x))
            .is_none()
    );
    history.follow_departure(&10, &110);
    assert!(history.facts.is_empty());
    history
        .observe(&HistoryObservation {
            kind: HistoryObservationKind::CardDiscarded {
                player: vizier_core::PlayerId(1),
                card: 11,
            },
            ..discarded
        })
        .unwrap();
    assert!(matches!(
        history.facts[0].kind,
        HistoryFactKind::Discarded { card: 11, .. }
    ));
}
