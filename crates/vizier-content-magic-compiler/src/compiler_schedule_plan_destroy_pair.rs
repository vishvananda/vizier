fn delayed_destroy_pair_binding(
    first: &EffectSpec,
    second: &EffectSpec,
) -> Option<(Recipient, Registration, ScheduledLink)> {
    let (
        EffectSpec::ScheduleEffect {
            boundary: first_boundary,
            unless_paid: None,
            effect:
                crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Target,
                    action: crate::ScheduledObjectAction::Destroy { condition: None },
                },
        },
        EffectSpec::ScheduleEffect {
            boundary: second_boundary,
            unless_paid: None,
            effect:
                crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::Destroy { condition: None },
                },
        },
    ) = (first, second)
    else {
        return None;
    };
    (first_boundary == second_boundary).then_some((
        Recipient::Target,
        Registration::Boundary {
            boundary: *first_boundary,
            activation_threshold: None,
        },
        ScheduledLink {
            timing: DelayedTiming::Boundary(*first_boundary),
            action: ScheduledAction::DestroySourceAndTarget,
            followup: None,
        },
    ))
}
