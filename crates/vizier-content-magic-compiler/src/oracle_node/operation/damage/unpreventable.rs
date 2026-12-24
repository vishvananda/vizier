//! "The damage can't be prevented" on the damage of a spell (rule 615.12).
//!
//! The spell makes a rule about its own damage, which holds for as long as it
//! is on the stack. Damage of another source can still be prevented.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk as _};
use vizier_rules::ActionKind;

use super::super::super::bindings::{Extent, Resolution, Scope};
use super::super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::super::{body, flow};

/// `None` for damage that can be prevented.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::DealDamage {
        source,
        preventable: false,
        ..
    } = operation
    else {
        return None;
    };
    // A permanent stays after its ability resolves, and a later instruction
    // of the same spell could deal damage that can be prevented.
    let spell_ends_with_it = matches!(source, ir::ObjectRef::Source)
        && scope.resolution == Resolution::Spell
        && scope.loop_player.is_none()
        && !lowering.damage_follows;
    if !spell_ends_with_it {
        return Some(Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("damage that no effect can prevent, from a lasting source"),
        )));
    }
    super::super::game_effect::push(scope, ActionKind::ForbidOwnDamagePrevention);
    let mut prevented = operation.clone();
    if let ir::Operation::DealDamage { preventable, .. } = &mut prevented {
        *preventable = true;
    }
    Some(super::deal_damage(lowering, scope, &prevented))
}

/// Whether one of `instructions` can deal damage.
pub(in super::super::super) fn deals_damage(instructions: &[ir::Instruction]) -> bool {
    struct Dealt(bool);
    impl Visitor for Dealt {
        fn operation(&mut self, operation: &ir::Operation) -> bool {
            self.0 |= matches!(
                operation,
                ir::Operation::DealDamage { .. }
                    | ir::Operation::DealDamageFromEach { .. }
                    | ir::Operation::FightEach { .. }
                    | ir::Operation::Keyword { .. }
            );
            !self.0
        }
    }
    let mut dealt = Dealt(false);
    for instruction in instructions {
        instruction.walk(&mut dealt);
    }
    dealt.0
}

/// The one damage of two branches that differ only in whether it can be
/// prevented.
struct Alternatives<'a> {
    condition: &'a ir::Condition,
    prevented: &'a ir::Operation,
    result: ir::ResultId,
    consumed: usize,
}

fn sole_damage(program: &ir::Program) -> Option<(&ir::ResultId, &ir::Operation)> {
    let [ir::Instruction::Effect { result, operation }] = program.instructions.as_slice() else {
        return None;
    };
    Some((result, operation))
}

fn alternatives(instructions: &[ir::Instruction]) -> Option<Alternatives<'_>> {
    let Some(ir::Instruction::If {
        condition,
        then,
        otherwise,
    }) = instructions.first()
    else {
        return None;
    };
    let (first, unstopped) = sole_damage(then)?;
    let (second, prevented) = sole_damage(otherwise)?;
    let mut same = unstopped.clone();
    let ir::Operation::DealDamage { preventable, .. } = &mut same else {
        return None;
    };
    if *preventable {
        return None;
    }
    *preventable = true;
    // The IR has no equality, so compare its serialized form.
    if serde_json::to_vec(&same).ok()? != serde_json::to_vec(prevented).ok()? {
        return None;
    }
    // A later "damage dealt this way" reads the join of both results.
    let joined = match instructions.get(1) {
        Some(ir::Instruction::Effect {
            result,
            operation: ir::Operation::JoinResults { results },
        }) if results.iter().map(|id| id.0).eq([first.0, second.0]) => Some(result),
        _ => None,
    };
    Some(Alternatives {
        condition,
        prevented,
        result: joined.unwrap_or(first).clone(),
        consumed: 1 + usize::from(joined.is_some()),
    })
}

/// "If <condition>, the damage can't be prevented": the rule is made under
/// the condition and one instruction deals the damage. `None` is another
/// instruction. The number is how many instructions it takes.
pub(in super::super::super) fn branches(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &[ir::Instruction],
    position: usize,
) -> Option<(usize, Lowered<()>)> {
    let instructions = program.get(position..)?;
    let found = alternatives(instructions)?;
    let ir::Operation::DealDamage { source, .. } = found.prevented else {
        return None;
    };
    if !matches!(source, ir::ObjectRef::Source)
        || scope.resolution != Resolution::Spell
        || scope.loop_player.is_some()
    {
        return None;
    }
    let consumed = found.consumed;
    let extent = scope.extent;
    let follows = lowering.damage_follows;
    if position != 0 || instructions.len() != consumed {
        scope.extent = Extent::Step;
    }
    lowering.damage_follows |= deals_damage(&instructions[consumed..]);
    let result = forbid_and_deal(lowering, scope, &found);
    lowering.damage_follows = follows;
    scope.extent = extent;
    Some((consumed, result))
}

fn forbid_and_deal(
    lowering: &mut Lowering,
    scope: &mut Scope,
    found: &Alternatives<'_>,
) -> Lowered<()> {
    let condition = lowering.field("condition", |lowering| {
        flow::lower_condition(lowering, scope, found.condition)
    })?;
    scope.emitter.open_block();
    super::super::game_effect::push(scope, ActionKind::ForbidOwnDamagePrevention);
    let forbid = scope.emitter.close_block();
    scope
        .emitter
        .push(flow::conditional(condition, false, forbid, Vec::new()));
    let damage = [ir::Instruction::Effect {
        result: found.result.clone(),
        operation: found.prevented.clone(),
    }];
    lowering.field("then", |lowering| {
        body::lower_instruction(lowering, scope, &damage).map(|_| ())
    })
}
