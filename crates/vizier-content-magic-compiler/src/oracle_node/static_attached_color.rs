//! A color change beside the other changes of the same permanents. Each
//! supplies its own layer (rule 613.1).
use super::{
    Change, ColorChange, Emitter, NodeStatic, Operation, PermanentType, ProgramKind,
    StaticPermanentSelector, contributions, selected_contribution,
};

/// Independent characteristic changes of one selection are emitted
/// together; the engine applies each contribution in its own layer.
pub(super) fn attached_color_changes(
    selector: StaticPermanentSelector,
    changes: &[Change],
) -> Option<NodeStatic> {
    // "This creature gets +1/+1 and is black" and "All creatures are black
    // and have deathtouch": as for one color change, a recipient that is not
    // the attached permanent takes only a set color.
    let set = changes
        .iter()
        .all(|change| !matches!(change, Change::Colors(ColorChange::Add(_))));
    if !(selector.attached_to_source() || set) {
        return None;
    }
    let mut color = None;
    let mut pump = None;
    let mut subtype = None;
    let mut keywords = Vec::new();
    for change in changes {
        match change {
            Change::Colors(value) if color.is_none() => color = Some(*value),
            Change::Pump(power, toughness) if pump.is_none() => pump = Some((*power, *toughness)),
            Change::Subtypes(edit) if subtype.is_none() => subtype = Some(edit),
            Change::Keyword(keyword) if !keywords.contains(keyword) => keywords.push(*keyword),
            Change::Colors(_)
            | Change::Pump(..)
            | Change::Subtypes(_)
            | Change::Keyword(_)
            | Change::Replace(_)
            | Change::CountPump(_)
            | Change::CountBase(_)
            | Change::ManaValueBase
            | Change::CounterBase(_)
            | Change::EntryLandType
            | Change::SecondLandType
            | Change::EntryColor
            | Change::RemoveKeyword(_)
            | Change::Control(_)
            | Change::Gain(_)
            | Change::Rule(_)
            | Change::BlockedBy(_)
            | Change::Grant(_)
            | Change::ExemptProtection(_)
            | Change::ProtectionMulticolored
            | Change::Characteristic(_) => return None,
        }
    }
    let color = color?;
    if changes.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || (pump.is_some() && selector.permanent_types != [PermanentType::Creature])
    {
        return None;
    }
    let mut emitter = Emitter::default();
    contributions(&mut emitter, pump, &[]);
    let (kind, mask) = color.contribution();
    let input = emitter.constant(i64::from(mask));
    emitter.push(Operation::EmitContribution {
        kind,
        inputs: vec![input],
    });
    contributions(&mut emitter, None, &keywords);
    if let Some(edit) = subtype {
        let [host] = selector.permanent_types.as_slice() else {
            return None;
        };
        edit.append(*host, &mut emitter, &mut Vec::new())?;
    }
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    if program
        .operations
        .iter()
        .filter(|operation| matches!(operation, Operation::EmitContribution { .. }))
        .count()
        > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    Some(selected_contribution(selector, program, keywords, false))
}
