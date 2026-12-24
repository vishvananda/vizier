use super::{Lowered, Lowering, NodeCapability, Scope, apply, ir};
fn spent_x_reveal_replacement(operation: &ir::Operation, cast: u32) -> bool {
    use ir::{
        DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, Duration,
        Instruction, KeywordAction, ObjectFilter, ObjectKind, ObjectRef, ObjectRef::EventSubject,
        ObjectState, Operation, PlayerRef::AbilityController, PlayerSet::One, ReplacedObjectEvent,
        ReplacementEvent,
    };
    let Operation::CreateReplacement {
        event: ReplacementEvent::Either(events),
        limit: ir::ReplacementLimit::UntilExpired,
        duration:
            Duration::WhileCastPermanentMatches {
                cast: duration_cast,
                filter: ObjectFilter::State(ObjectState::FaceDown),
            },
        body,
    } = operation
    else {
        return false;
    };
    if cast != duration_cast.0
        || !matches!(
            body.instructions.as_slice(),
            [Instruction::Effect {
                operation: Operation::Keyword {
                    actor: One(AbilityController),
                    action: KeywordAction::TurnFaceUp {
                        object: EventSubject
                    },
                },
                ..
            }]
        )
    {
        return false;
    }
    let [_, _, _, _] = events.as_slice() else {
        return false;
    };
    let permanent = |filter: &ObjectFilter| {
        matches!(filter,
        ObjectFilter::SameObject(ObjectRef::PermanentFromCast(result)) if cast == result.0)
    };
    let object_event = |expected| {
        events.iter().any(|event| {
            matches!(event,
        ReplacementEvent::Object { event, objects } if *event == expected && permanent(objects))
        })
    };
    object_event(ReplacedObjectEvent::AssignsCombatDamage)
        && object_event(ReplacedObjectEvent::BecomesTapped)
        && events.iter().any(|event| {
            matches!(event, ReplacementEvent::Damage(DamageEvent {
            source_kind: ObjectKind::Permanent,
            sources,
            recipients: DamageRecipients::Any,
            kind: DamageKind::Any,
            grouping: DamageGrouping::SourceRecipient,
            subject: DamageSubject::Source,
        }) if permanent(sources))
        })
        && events.iter().any(|event| {
            matches!(event, ReplacementEvent::Damage(DamageEvent {
            source_kind: ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: DamageRecipients::Objects(recipients),
            kind: DamageKind::Any,
            grouping: DamageGrouping::SourceRecipient | DamageGrouping::Recipient,
            subject: DamageSubject::Recipient,
        }) if permanent(recipients))
        })
}

/// Each operation contributes one receipt. The last node installs the
/// deployed action only after its successor, expiry, and event operands agree.
pub(super) fn spent_x_operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    use super::super::bindings::SpentXFaceDown as Stage;
    let result = scope.result;
    match scope.spent_x_face_down {
        Some(Stage::Choosing) if super::super::objects::spent_x_creature_choice(operation) => {
            if let Some(result) = result.filter(|id| *id != u32::MAX) {
                scope.spent_x_face_down = Some(Stage::Selected(result));
                return Ok(());
            }
        }
        Some(Stage::Casting(selected))
            if super::super::movement::spent_x_face_down_cast(operation, selected) =>
        {
            if let Some(result) = result.filter(|id| *id != u32::MAX && *id != selected) {
                scope.spent_x_face_down = Some(Stage::Cast(result));
                return Ok(());
            }
        }
        Some(Stage::Cast(cast)) if spent_x_reveal_replacement(operation, cast) => {
            let controller = scope.controller();
            apply(
                scope,
                vizier_rules::ActionKind::MayCastCreatureCardFaceDown,
                vec![controller],
                vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            );
            scope.spent_x_face_down = Some(Stage::Complete);
            return Ok(());
        }
        Some(
            Stage::Choosing
            | Stage::Selected(_)
            | Stage::Paid { .. }
            | Stage::Casting(_)
            | Stage::Cast(_)
            | Stage::Complete,
        )
        | None => {}
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Binding("spent X face-down choice"),
    ))
}
