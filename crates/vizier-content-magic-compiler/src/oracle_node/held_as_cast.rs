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
    let spell = spell.map(NodeAbility::Spell);
    beside(lowering, ability, condition, spell)
}

/// The ability and the one that holds the condition of its card.
fn beside(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    held: Lowered<NodeAbility>,
) -> Lowered<NodeAbility> {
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
    // A scoped rule already has a guard. Keep it on its printed part,
    // separately from the condition that the caster records.
    let mut held = held?;
    let guarded = if let NodeAbility::Group(group) = &mut held
        && group.kind == GroupKind::Conditional
        && group.parts.len() == 1
        && group.parts[0].condition.is_some()
        && group.declaration.is_none()
        && group.catalog.is_none()
    {
        group.parts.remove(0)
    } else {
        part(held, None, None)
    };
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "",
        listed: false,
        declaration: None,
        parts: vec![guarded, part(holder, Some(condition), Some(MECHANIC))],
        catalog: None,
    })))
}

/// The body of the spell of a line, also where an ability that holds its
/// condition stands beside it.
pub(crate) fn spell_body(ability: &mut NodeAbility) -> Option<&mut super::frame::NodeBody> {
    if let NodeAbility::Spell(body) = ability {
        return Some(body);
    }
    let NodeAbility::Group(group) = ability else {
        return None;
    };
    let [spell, holder] = group.parts.as_mut_slice() else {
        return None;
    };
    if let NodeAbility::Spell(body) = &mut spell.ability
        && holder.mechanic_id == Some(MECHANIC)
    {
        Some(body)
    } else {
        None
    }
}

/// The ability that reads "if you revealed a Dragon card or controlled a
/// Dragon as you cast this spell" ([`cast_facts`](super::cast_facts) reads the
/// condition itself), or `None` for every other ability. Only a face with the
/// optional cost that reveals such a card has one, so no other face is read.
pub(super) fn holding(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Option<Lowered<NodeAbility>> {
    let reveal = matches!(
        lowering.optional_cost(),
        Some(super::cast_facts::OptionalCost::Reveal(_))
    );
    if lowering.held_condition || !reveal {
        return None;
    }
    let objects = if let ir::Ability::Scoped {
        condition: Some(guard),
        zones,
        ..
    } = ability
        && matches!(zones.as_slice(), [ir::EventZone::Stack])
    {
        super::cast_facts::as_cast_pair(guard, lowering.optional_cost())?.clone()
    } else {
        controlled(&serde_json::to_value(ability).ok()?)?
    };
    let condition = ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(of_the_caster(objects)?)),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::GreaterOrEqual,
            value: ir::Expr::Constant(1),
        },
    };
    lowering.held_condition = true;
    let held = super::frame::lower_ability(lowering, ability);
    lowering.held_condition = false;
    Some(beside(lowering, ability, &condition, held))
}

/// The members of a set that the caster controls: "you controlled" names the
/// player beside the set.
fn of_the_caster(set: ir::ObjectSet) -> Option<ir::ObjectSet> {
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = set
    else {
        return None;
    };
    let own = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    Some(ir::ObjectSet::Zone {
        scope,
        kind,
        filter: ir::ObjectFilter::AllOf(vec![filter, own]),
    })
}

/// The set of the first "you controlled ... as you cast this spell" in the
/// syntax tree. One pass over the tree.
fn controlled(tree: &serde_json::Value) -> Option<ir::ObjectSet> {
    match tree {
        serde_json::Value::Object(members) => members
            .get("kind")
            .filter(|kind| kind.as_str() == Some("AsCast"))
            .and_then(|_| tree.pointer("/args/action/Controlled"))
            .and_then(|set| serde_json::from_value(set.clone()).ok())
            .or_else(|| members.values().find_map(controlled)),
        serde_json::Value::Array(items) => items.iter().find_map(controlled),
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::String(_) => None,
    }
}

/// The answer that the resolving spell keeps, for the condition that
/// [`modes`] wrote.
pub(super) fn read(
    lowering: &Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Register> {
    if !lowering.held_condition {
        return None;
    }
    let test = if let Some(test) =
        super::cast_facts::held_condition(condition, lowering.optional_cost())
    {
        test
    } else if matches!(
        condition,
        ir::Condition::AsCast {
            player: ir::PlayerRef::AbilityController,
            action: ir::AsCastAction::Controlled(_),
        }
    ) {
        CastTest {
            fact: CastFact::HeldAsCast,
            negated: false,
        }
    } else {
        return None;
    };
    // A resolving spell asks about itself; an entry change asks about the
    // card that has not moved yet (rule 614.12).
    let subject = if scope.resolution == Resolution::Spell {
        None
    } else {
        Some(scope.source_object()?)
    };
    let code = scope.emitter.constant(i64::from(test.code()));
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: if subject.is_some() {
            QueryKind::ObjectCastTest
        } else {
            QueryKind::SpellCastTest
        },
        inputs: subject.into_iter().chain([code]).collect(),
    });
    Some(out)
}
