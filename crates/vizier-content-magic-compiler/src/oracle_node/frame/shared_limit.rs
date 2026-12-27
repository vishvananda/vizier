//! "Up to three creatures from the battlefield and/or creature cards from
//! graveyards": two slots of the IR that share one count limit are one group
//! of targets over two kinds of object (rule 115.1). The body acts on both
//! slots together, and reads them in no other way.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};

use super::two_kinds::{self, Kind};
use super::{Frame, NodeBody};
use crate::oracle_node::context::{Lowered, Lowering};

/// `None` is another announcement, or a body that tells the slots apart.
pub(super) fn lower(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    let [first, second] = announcement.targets.as_slice() else {
        return None;
    };
    let shares = matches!(
        second.constraints.as_slice(),
        [ir::SelectionConstraint::SharesLimitWith(ir::TargetSlot(0))]
    );
    if announcement.modes.is_some()
        || !first.constraints.is_empty()
        || !shares
        || serde_json::to_value(&first.count).ok()? != serde_json::to_value(&second.count).ok()?
    {
        return None;
    }
    let body = together(program)?;
    let mut alone = second.clone();
    alone.constraints.clear();
    alone.slot = first.slot.clone();
    let mode = |target: ir::TargetSpec| ir::Mode {
        announcement: ir::Announcement {
            targets: vec![target],
            modes: None,
        },
        body: body.clone(),
        weight: 1,
        requires: None,
    };
    let (first, second) = (mode(first.clone()), mode(alone));
    let options = [
        (
            &first,
            &first.announcement.targets[0],
            two_kinds::kind(&first.announcement.targets[0])?,
        ),
        (
            &second,
            &second.announcement.targets[0],
            two_kinds::kind(&second.announcement.targets[0])?,
        ),
    ];
    if options[0].2 == Kind::Spell || options[1].2 == Kind::Spell {
        return None;
    }
    Some(two_kinds::join(lowering, frame, announcement, &options))
}

/// The program that acts on one group where `program` acts on the union of
/// the two. `None` when it names a target in another way.
fn together(program: &ir::Program) -> Option<ir::Program> {
    let mut tree = serde_json::to_value(program).ok()?;
    let union = json!({
        "kind": "Union",
        "args": [{"kind": "Targets", "args": 0}, {"kind": "Targets", "args": 1}],
    });
    let mut unions = 0;
    replace(&mut tree, &union, &mut unions)?;
    (unions > 0)
        .then(|| serde_json::from_value(tree).ok())
        .flatten()
}

/// Put the first group in place of each union. `None` at another read of a
/// target.
fn replace(node: &mut Value, union: &Value, unions: &mut usize) -> Option<()> {
    if node == union {
        *node = json!({"kind": "Targets", "args": 0});
        *unions += 1;
        return Some(());
    }
    if let Value::Object(fields) = node {
        if fields
            .get("kind")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind.starts_with("Target"))
        {
            return None;
        }
        for member in fields.values_mut() {
            replace(member, union, unions)?;
        }
    } else if let Value::Array(members) = node {
        for member in members {
            replace(member, union, unions)?;
        }
    }
    Some(())
}
