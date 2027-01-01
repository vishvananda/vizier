//! The division of an amount among targets, fixed as the spell or ability is
//! announced (rule 601.2d).
//!
//! Work: one read of the count and the total of one slot.

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Register, SelectorKind, ValueType};

use super::bindings::{Scope, TargetGroup};
use super::context::{Lowered, Lowering, NodeCapability};
use super::targets::legal_targets;

#[derive(Debug)]
pub(super) struct Division {
    pub ability: Register,
    pub group: Register,
    pub targets: Register,
    pub total: Register,
    pub objects: bool,
    pub consumed: bool,
}

impl Division {
    /// Later instructions read "those creatures" from the group that the
    /// amount is divided among.
    pub(super) fn bind_group(&self, scope: &mut Scope, slot: u16, maximum: u16) {
        let targets = self.targets;
        let objects = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsFromTargets,
            inputs: vec![targets],
            maximum,
        });
        scope.bindings.bind_group(
            slot,
            TargetGroup {
                targets,
                objects,
                maximum,
                permanent: true,
            },
        );
    }

    /// A division must supply exactly one consumer. The announcement
    /// receives the ability and, for a variable total, the chosen X.
    pub(super) fn check(
        &self,
        lowering: &mut Lowering,
        program: &ir::Program,
        parameters: &[Register],
    ) -> Lowered<()> {
        // The announcement divides the total for the ability; the other
        // parameters belong to the rest of the instructions.
        if self.consumed && parameters.first() == Some(&self.ability) {
            return Ok(());
        }
        Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("target division"),
        ))
    }
}

/// The number that is divided, and whether the shares may add up to less.
pub(super) fn stated_total(total: &ir::Expr) -> (&ir::Expr, bool) {
    if let ir::Expr::DistributionUpTo(number) = total {
        (number, true)
    } else {
        (total, false)
    }
}

/// The bounds of a divided group. Each chosen target receives at least one
/// (rule 601.2d), so a total also bounds the number of targets.
pub(super) fn divided_bounds(count: &ir::Count, total: &ir::Expr) -> Option<(u16, u16)> {
    if matches!(count, ir::Count::UpTo(max) if same_total(max, total)) {
        return Some((0, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
    }
    let printed = |value: &ir::Expr| {
        if let ir::Expr::Constant(value) = value {
            u16::try_from(*value)
                .ok()
                .filter(|value| *value <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        } else {
            None
        }
    };
    let (minimum, maximum) = match count {
        ir::Count::Exactly(value) => (printed(value)?, printed(value)?),
        ir::Count::UpTo(maximum) => (0, printed(maximum)?),
        ir::Count::Between { minimum, maximum } => (printed(minimum)?, printed(maximum)?),
        // Each target takes at least one, so the total bounds the number.
        ir::Count::AnyNumber => (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS),
        ir::Count::All
        | ir::Count::AtLeast(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::PerPlayer { .. } => return None,
    };
    // A computed total other than X is one that the announcement cannot read.
    let shared = if let ir::Expr::Constant(total) = total {
        *total >= i64::from(minimum).max(1)
    } else {
        matches!(total, ir::Expr::AnnouncedX)
    };
    (minimum <= maximum && maximum > 0 && shared).then_some((minimum, maximum))
}

/// Whether the total is a number that the game counts, over a group that
/// only the total bounds. The announcement itself knows X plus a number.
pub(super) fn counted_total(count: &ir::Count, total: &ir::Expr) -> bool {
    !matches!(total, ir::Expr::Constant(_) | ir::Expr::AnnouncedX)
        && divided_bounds(count, total).is_none()
        && (matches!(count, ir::Count::AnyNumber)
            || matches!(count, ir::Count::UpTo(maximum)
                if format!("{maximum:?}") == format!("{total:?}")))
}

/// Each chosen target must receive at least one. The number available
/// for distribution is also the upper bound on the number of targets.
fn same_total(bound: &ir::Expr, total: &ir::Expr) -> bool {
    use ir::Expr;
    match (bound, total) {
        (Expr::Constant(n), Expr::Constant(m)) => n == m && *n > 0,
        (Expr::AnnouncedX, Expr::AnnouncedX) => true,
        (Expr::Add(bound_x, extra), Expr::Add(total_x, added)) => matches!(
            (bound_x.as_ref(), extra.as_ref(), total_x.as_ref(), added.as_ref()),
            (Expr::AnnouncedX, Expr::Constant(n), Expr::AnnouncedX, Expr::Constant(m))
                if n == m && *n > 0
        ),
        _ => false,
    }
}

pub(super) fn division(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    total: &ir::Expr,
    permanent: bool,
) -> Lowered<Division> {
    let (total, at_most) = stated_total(total);
    // Outside a spell or an entry trigger, the announcement divides a
    // printed total: it reads no X of another object.
    let counted = counted_total(&target.count, total);
    let announced = counted
        || scope.resolution == super::bindings::Resolution::Spell
        // The chosen casting form has its own announcement (601.2b–d).
        // Its variable cost binds X before the target shares are chosen.
        || (scope.spell_mode && scope.variable_x && matches!(total, ir::Expr::AnnouncedX))
        || scope.source_entry
        || matches!(total, ir::Expr::Constant(_));
    if target.slot.0 != 0
        || target.players.is_some()
        || !(permanent || matches!(target.kind, ir::TargetKind::DamageRecipient))
        || !announced
    {
        let gap =
            NodeCapability::Engine("a division over targets of a later slot or another object");
        return Err(lowering.refuse("TargetSpec", target, gap));
    }
    // Only a number that the game counts has a form that need not be used up.
    if at_most && !counted {
        let gap = NodeCapability::Engine("a division of up to a printed or announced number");
        return Err(lowering.refuse("TargetSpec", target, gap));
    }
    let ability = scope.ability();
    let total = if counted {
        scope.emitter.constant(if at_most {
            vizier_content_magic::COUNTED_DIVISION_AT_MOST
        } else {
            vizier_content_magic::COUNTED_DIVISION_TOTAL
        })
    } else {
        super::values::lower_int(lowering, scope, total)?
    };
    let (group, targets) = legal_targets(scope, 1, vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    Ok(Division {
        ability,
        group,
        targets,
        total,
        objects: permanent,
        consumed: false,
    })
}
