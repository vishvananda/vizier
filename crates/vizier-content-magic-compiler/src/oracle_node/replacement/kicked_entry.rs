//! "If this creature was kicked, it enters with": counters, and a keyword or
//! a quoted ability beside them.

use oracle_ir_grammar::model::ir;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::group::{self, NodeGroup, PartRole};
use super::super::{NodeAbility, frame};
use super::{NodeReplacement, entry_change, entry_condition, kicked};
use crate::compiler_kicked_entry::{Rider, guard};

/// "If this creature was kicked with its [cost] kicker": the card holds the
/// record before the permanent moves (rules 400.7d and 702.33e).
pub(super) fn names_cost(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::KickedWith(_),
        }
    )
}

/// What the sentence gives the permanent besides counters.
enum Grant<'a> {
    Nothing,
    Keyword(&'a ir::Keyword),
    Ability(&'a ir::Ability),
}

fn counters(instruction: &ir::Instruction) -> Option<&ir::EventChange> {
    let change = super::modification(instruction)?;
    matches!(change, ir::EventChange::AddCounters { .. }).then_some(change)
}

fn counted(body: &ir::Program) -> bool {
    body.instructions.iter().any(|instruction| {
        matches!(
            super::modification(instruction),
            Some(ir::EventChange::AddCounters { amount, .. })
                if !matches!(amount, ir::Expr::Constant(1..))
        )
    })
}

/// Each kind of counter, then at most one grant.
fn split(body: &ir::Program) -> Option<(Vec<&ir::EventChange>, Grant<'_>)> {
    let mut changes = Vec::new();
    let mut rest = body.instructions.as_slice();
    while let [first, tail @ ..] = rest
        && let Some(change) = counters(first)
    {
        changes.push(change);
        rest = tail;
    }
    if changes.is_empty() {
        return None;
    }
    let grant = match rest {
        [] => Grant::Nothing,
        [instruction] => {
            let ir::EventChange::Entry(ir::BattlefieldState::Changes(granted)) =
                super::modification(instruction)?
            else {
                return None;
            };
            match granted.as_slice() {
                [ir::Change::GrantKeyword(keyword)] => Grant::Keyword(keyword),
                [ir::Change::GrantAbility(ability)] => Grant::Ability(ability),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some((changes, grant))
}

/// The entry changes of a kicked permanent, one program for each kind of
/// counter. The grant goes with the first counter that gives no keyword.
pub(super) fn lower(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    // "Kicked" needs no program of its own: the entry program asks it. A
    // count that is read as the permanent enters keeps its program, and the
    // condition gets one beside it.
    let program = if kicked(condition) && !counted(body) {
        None
    } else {
        Some(entry_condition::program(lowering, condition, false)?)
    };
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no kicked entry change but counters and one keyword"),
        )
    };
    let Some((changes, grant)) = split(body) else {
        return Err(invalid(lowering));
    };
    // A rider is written into the guard of a constant count only.
    if counted(body) && !matches!(grant, Grant::Nothing) {
        return Err(invalid(lowering));
    }
    let mut entries = changes
        .into_iter()
        .map(|change| entry_change(lowering, change))
        .collect::<Lowered<Vec<NodeReplacement>>>()?;
    let mut companion = None;
    let rider = match grant {
        Grant::Nothing => None,
        Grant::Keyword(keyword) => {
            let keyword = super::super::keyword::marker(lowering, keyword)?;
            Some(Rider::Keyword(keyword))
        }
        Grant::Ability(ability) => {
            companion = Some(granted(lowering, ability)?);
            Some(Rider::Ability)
        }
    };
    let holder = match rider {
        Some(_) => Some(
            entries
                .iter()
                .position(|entry| entry.counter_keyword.is_none())
                .ok_or_else(|| invalid(lowering))?,
        ),
        None => None,
    };
    let mut parts = Vec::new();
    for (index, mut entry) in entries.drain(..).enumerate() {
        let own = rider.filter(|_| holder == Some(index));
        // The engine grants from the kicked form, which a paid cost satisfies
        // too (rule 702.33e).
        if program.is_none() || own.is_some() {
            entry.program = guard(entry.program, own);
        }
        if let Some(Rider::Keyword(keyword)) = own {
            entry.counter_keyword = Some(keyword);
        }
        let role = if matches!(own, Some(Rider::Ability)) {
            PartRole::EntryGrant
        } else {
            PartRole::Printed
        };
        parts.push(group::NodePart {
            condition: program.clone(),
            ..group::part(NodeAbility::Replacement(entry), role)
        });
    }
    let Some(companion) = companion else {
        // One unconditional program is the ability itself.
        if let [part] = parts.as_slice()
            && part.condition.is_none()
        {
            return Ok(parts.remove(0).ability);
        }
        return Ok(group::printed_parts(parts));
    };
    parts.push(companion);
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: group::GroupKind::Conditional,
        keyword: "",
        listed: false,
        declaration: None,
        parts,
        catalog: None,
    })))
}

/// The quoted ability as a definition that only the grant gives.
fn granted(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<group::NodePart> {
    let lowered = lowering.field("body", |lowering| frame::lower_ability(lowering, ability))?;
    let mut companion = match lowered {
        NodeAbility::Group(mut lowered) if lowered.parts.len() == 1 => lowered.parts.remove(0),
        node @ (NodeAbility::Activated(_) | NodeAbility::Triggered(_) | NodeAbility::Static(_)) => {
            group::part(node, PartRole::SourceCompanion)
        }
        NodeAbility::Group(_)
        | NodeAbility::Spell(_)
        | NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Replacement(_) => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Slot("one entry grant"),
            ));
        }
    };
    companion.role = PartRole::SourceCompanion;
    Ok(companion)
}
