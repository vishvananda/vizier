use super::{crossed_chapters, is_final_chapter, record_chapter};
use vizier_content_magic::{
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};

#[test]
fn shared_final_line_distinguishes_each_chapter_symbol() {
    let shared = TriggerDefinition {
        event: TriggerEventKind::SagaChapter(2),
        additional_events: vec![TriggerEventKind::SagaChapter(3)],
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    let symbols = (1..=3)
        .filter(|chapter| shared.observes(TriggerEventKind::SagaChapter(*chapter)))
        .collect::<Vec<_>>();
    assert_eq!(
        crossed_chapters(symbols.iter().copied(), 1, 2).collect::<Vec<_>>(),
        [2]
    );
    assert_eq!(
        crossed_chapters(symbols.iter().copied(), 2, 3).collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(
        crossed_chapters(symbols.iter().copied(), 1, 3).collect::<Vec<_>>(),
        [2, 3]
    );
    assert!(
        crossed_chapters(symbols.iter().copied(), 3, 3)
            .next()
            .is_none()
    );

    let mut earlier = shared.clone();
    record_chapter(&mut earlier, 2);
    assert_eq!(earlier.event, TriggerEventKind::SagaChapter(2));
    assert!(earlier.additional_events.is_empty());
    assert!(!is_final_chapter(&earlier, 3));

    let mut final_chapter = shared.clone();
    record_chapter(&mut final_chapter, 3);
    assert_eq!(final_chapter.event, TriggerEventKind::SagaChapter(3));
    assert!(final_chapter.additional_events.is_empty());
    assert!(is_final_chapter(&final_chapter, 3));
    assert_eq!(shared.additional_events, [TriggerEventKind::SagaChapter(3)]);
    assert_eq!(earlier.subject, final_chapter.subject);
    let crossed_both = [earlier, final_chapter];
    assert_eq!(
        crossed_both
            .iter()
            .filter(|event| is_final_chapter(event, 3))
            .count(),
        1
    );
}
