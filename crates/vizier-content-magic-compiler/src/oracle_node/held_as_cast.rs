//! "... instead if you controlled a Mount as you cast this spell": the grammar
//! gives two implied modes, one that requires the condition and one that
//! requires its negation. The condition is read once, as the casting is
//! completed (rules 601.2i and 608.2h; a Mount that paid for the spell does
//! not count), and the spell keeps the answer. So the spell is one program with
//! two branches beside an ability that holds the condition.
//!
//! Work: linear in the two bodies.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, RestrictionKind, ValueType};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering};
use super::frame::NodeAbility;
use super::group::{GroupKind, NodeGroup, NodePart, PartRole};
use super::static_ability::NodeStatic;
use crate::{CastFact, CastTest};

/// The mechanic of the ability that holds the condition of the spell.
pub(crate) const MECHANIC: &str = "casting.held_condition";

/// The spell of two complementary modes, or `None` when it is no such spell.
pub(super) fn modes(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    let selection = announcement.modes.as_ref()?;
    let [held, other] = selection.options.as_slice() else {
        return None;
    };
    if !matches!(selection.mechanism, ir::ModeMechanism::Implied)
        || !matches!(
            selection.count,
            ir::ModeCount {
                minimum: ir::Expr::Constant(1),
                maximum: ir::Expr::Constant(1)
            }
        )
        || selection.budget.is_some()
        || !announcement.targets.is_empty()
        || !body.instructions.is_empty()
        || held.weight != 1
        || other.weight != 1
        || !same(&held.announcement, &other.announcement)
    {
        return None;
    }
    let condition = held.requires.as_ref()?;
    let Some(ir::Condition::Not(negated)) = other.requires.as_ref() else {
        return None;
    };
    if !same(negated.as_ref(), condition) {
        return None;
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let program = ir::Program {
        instructions: vec![ir::Instruction::If {
            condition: ir::Condition::AsCast {
                player: ir::PlayerRef::AbilityController,
                action: ir::AsCastAction::Controlled(objects.as_ref().clone()),
            },
            then: held.body.clone(),
            otherwise: other.body.clone(),
        }],
    };
    Some(build(
        lowering,
        ability,
        condition,
        &held.announcement,
        &program,
    ))
}

/// The syntax tree has no equality of its own.
fn same<T: serde::Serialize>(left: &T, right: &T) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}

fn build(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Lowered<NodeAbility> {
    let outer = std::mem::replace(&mut lowering.held_condition, true);
    let spell = super::frame::lower_plain_spell(lowering, announcement, program);
    lowering.held_condition = outer;
    let condition = super::casting::caster_program(lowering, ability, condition)?;
    let holder = NodeAbility::Static(NodeStatic {
        contribution: None,
        grant: None,
        effects: Vec::new(),
        program: super::mechanic_cast::restriction(RestrictionKind::HeldAsCast, &[]),
        zones: None,
        additional_costs: Vec::new(),
        event_body: None,
    });
    let part = |ability, condition, mechanic_id| NodePart {
        ability,
        role: PartRole::Printed,
        syntax_form: None,
        mechanic_id,
        preparation: None,
        condition,
        effects: Vec::new(),
        duration: None,
    };
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "",
        listed: false,
        declaration: None,
        parts: vec![
            part(NodeAbility::Spell(spell?), None, None),
            part(holder, Some(condition), Some(MECHANIC)),
        ],
        catalog: None,
    })))
}

/// The answer that the resolving spell keeps, for the condition that
/// [`modes`] wrote.
pub(super) fn read(
    lowering: &Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Register> {
    if !lowering.held_condition
        || scope.resolution != Resolution::Spell
        || !matches!(
            condition,
            ir::Condition::AsCast {
                player: ir::PlayerRef::AbilityController,
                action: ir::AsCastAction::Controlled(_),
            }
        )
    {
        return None;
    }
    let test = CastTest {
        fact: CastFact::HeldAsCast,
        negated: false,
    };
    let code = scope.emitter.constant(i64::from(test.code()));
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SpellCastTest,
        inputs: vec![code],
    });
    Some(out)
}
