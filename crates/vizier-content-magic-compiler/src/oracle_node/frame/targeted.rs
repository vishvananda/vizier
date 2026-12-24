use super::{Frame, Lowered, NodeBody, Scope, attachment, ir};

pub(super) fn complete(
    frame: Frame,
    scope: &Scope,
    announcement: &ir::Announcement,
    program: &ir::Program,
    targets: &[crate::TargetSpec],
) -> Option<Lowered<NodeBody>> {
    if let [target] = targets
        && let Some(guarded) = super::super::guarded::single_target(scope, target, program)
    {
        return Some(Ok(NodeBody {
            targets: targets.to_vec(),
            ..guarded
        }));
    }
    if scope.bindings.single_permanent_target()
        && let Some(body) = permanent_target_body(frame, program)
    {
        return Some(Ok(NodeBody {
            targets: targets.to_vec(),
            ..body
        }));
    }
    if frame == Frame::Spell
        && let Some(body) = super::super::object_payments::targeted(announcement, targets, program)
    {
        return Some(Ok(body));
    }
    // The public choice constructor supplies the target validation and
    // continuation together. Keep the predicate checked by the announcement.
    if frame == Frame::Spell
        && let Some(selection) = super::super::public_choice::prefixed(announcement, program)
    {
        return Some(Ok(NodeBody {
            targets: targets.to_vec(),
            ..NodeBody::from_program(selection)
        }));
    }
    None
}

fn permanent_target_body(frame: Frame, program: &ir::Program) -> Option<NodeBody> {
    if matches!(frame, Frame::Activated { .. }) {
        super::super::continuous::target_interval(program)
    } else if frame == Frame::Spell {
        attachment::equipment_body(program)
    } else {
        None
    }
}
