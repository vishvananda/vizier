//! The frame of a body that runs in place of a replaced event (rule 614.1a).

use oracle_ir_grammar::model::ir;
use vizier_rules::ProgramKind;

use super::{Frame, Lowered, Lowering, NodeBody, captures, lower_spell};
use crate::oracle_node::bindings::{EventAmount, EventPlayer};

/// Lower a body of the ability's controller. It binds "you", the source of
/// the ability and, for an event that has one, the amount of the replaced
/// event. It announces nothing.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    program: &ir::Program,
    amount: EventAmount,
) -> Lowered<NodeBody> {
    let mut frame = captures::unbound_trigger();
    if let Frame::Triggered {
        reads_source,
        damage_amount,
        event_player,
        ..
    } = &mut frame
    {
        *reads_source = true;
        *damage_amount = amount;
        if lowering.replaced_player {
            *event_player = EventPlayer::Available;
        }
    }
    let nothing = ir::Announcement {
        targets: Vec::new(),
        modes: None,
    };
    let enclosing = std::mem::replace(&mut lowering.event_body, true);
    let lowered = lower_spell(lowering, frame, &nothing, program);
    lowering.event_body = enclosing;
    let mut body = lowered?;
    body.program.kind = ProgramKind::TriggerResolution;
    Ok(body)
}
