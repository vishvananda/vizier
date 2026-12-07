use crate::{TriggerDefinition, TriggerEventKind, TriggerSubject};

pub(crate) fn valid(trigger: &TriggerDefinition) -> bool {
    let TriggerEventKind::SagaChapter(first) = trigger.event else {
        return !trigger
            .additional_events
            .iter()
            .any(|event| matches!(event, TriggerEventKind::SagaChapter(_)));
    };
    trigger.subject == TriggerSubject::Source && (1..=10).contains(&first)
        && trigger.captures.is_empty()
        && trigger.additional_events.iter().all(|event| {
            matches!(event, TriggerEventKind::SagaChapter(chapter) if *chapter > first && *chapter <= 10)
        })
}
