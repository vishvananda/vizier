//! "When this creature becomes monstrous": X in the ability is the X of the
//! monstrosity (rule 701.37c), which is the amount of that event. So the body
//! and the targets read it as the event's amount.
//!
//! Work: one walk of the ability, linear in its nodes.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{VisitorMut, WalkMut as _};

use super::trigger::NodeTrigger;
use crate::TriggerEventKind;

struct AsEventAmount;

impl VisitorMut for AsEventAmount {
    fn expr_end(&mut self, expr: &mut ir::Expr) {
        if matches!(expr, ir::Expr::AnnouncedX) {
            *expr = ir::Expr::EventAmount;
        }
    }
}

pub(super) fn as_event_amount(
    trigger: Option<&NodeTrigger>,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<(ir::Announcement, ir::Program)> {
    let trigger = trigger?;
    if trigger.spec.event != TriggerEventKind::BecomesMonstrous || !trigger.alternatives.is_empty()
    {
        return None;
    }
    let (mut announcement, mut body) = (announcement.clone(), body.clone());
    announcement.walk_mut(&mut AsEventAmount);
    body.walk_mut(&mut AsEventAmount);
    Some((announcement, body))
}
