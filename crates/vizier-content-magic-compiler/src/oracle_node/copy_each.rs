//! One copy for each new target of a spell or ability (rules 707.10d and
//! 707.10e): "for each other creature that spell could target", "for each
//! other permanent or player", and "the copy targets ..." a named object.
//!
//! One action takes the stack object, the player who controls the copies and
//! the recipients. The engine keeps the legal ones.

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, Register, ValueType};

/// The parts of the printed copy.
pub(super) struct Copy<'a> {
    pub operation: &'a ir::Operation,
    pub actor: &'a ir::PlayerRef,
    pub object: &'a ir::ObjectRef,
    pub times: &'a ir::Expr,
    pub exceptions: &'a Vec<ir::CopyException>,
    /// The named recipients. Absent, every other permanent and player that
    /// the original could target.
    pub recipients: Option<&'a ir::ObjectSet>,
}

fn refuse(lowering: &mut Lowering, copy: &Copy<'_>, gap: &'static str) -> super::context::Refused {
    lowering.refuse("Operation", copy.operation, NodeCapability::Engine(gap))
}

pub(super) fn lower(lowering: &mut Lowering, scope: &mut Scope, copy: &Copy<'_>) -> Lowered<()> {
    if !matches!(copy.times, ir::Expr::Constant(1)) {
        return Err(refuse(lowering, copy, "several copies for each new target"));
    }
    let definition = if copy.exceptions.is_empty() {
        None
    } else {
        let definition = super::tokens::copy::exception_definition(
            lowering,
            "Operation",
            copy.operation,
            copy.exceptions,
        )?;
        // The legal targets are those of the copied values.
        if definition
            .copy_changes
            .iter()
            .copied()
            .any(super::stack_target::changes_target_legality)
        {
            return Err(refuse(
                lowering,
                copy,
                "new targets for a copy of another type or color",
            ));
        }
        if copy.recipients.is_none() {
            return Err(refuse(
                lowering,
                copy,
                "exceptions of a copy for every legal target",
            ));
        }
        Some(definition)
    };
    let target = if let ir::ObjectRef::Target { slot, index } = copy.object {
        let target = scope
            .bindings
            .target(slot.0, *index)
            .map(|binding| binding.register)
            .filter(|register| {
                scope.bindings.stack_targets.contains(register)
                    || scope.bindings.spell_targets.contains(register)
            });
        let Some(target) = target else {
            return Err(refuse(lowering, copy, "a copy of this targeted object"));
        };
        Some(target)
    } else if super::stack_target::names_cast_spell(scope.subject_role, copy.object)
        && !scope.bindings.announces()
    {
        None
    } else {
        return Err(refuse(
            lowering,
            copy,
            "this copy of an observed stack object",
        ));
    };
    // The observed spell is the first object parameter of the program, so it
    // is bound before a recipient can read the source.
    let object = match target {
        Some(target) => super::object_refs::object_of(scope, target),
        None => super::stack_target::observed_spell(scope),
    };
    let copier = lowering.field("actor", |lowering| {
        super::players::lower_player(lowering, scope, copy.actor)
    })?;
    let every = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: every,
        value: copy.recipients.is_none(),
    });
    let mut inputs = vec![object, copier, every];
    if let Some(recipients) = copy.recipients {
        inputs.push(recipient_set(lowering, scope, recipients)?);
    }
    if let Some(definition) = definition {
        inputs.push(scope.emitter.parameter(ValueType::Definition));
        scope.tokens.push(definition);
    }
    super::operation::apply(
        scope,
        ActionKind::CopyStackObjectForEach,
        inputs,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

fn recipient_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::ObjectSet,
) -> Lowered<Register> {
    let objects = super::objects::lower_objects(lowering, scope, recipients)?;
    Ok(match objects {
        Objects::Set(set, _) => set,
        Objects::One(object) => {
            let object = super::object_refs::object_of(scope, object);
            let set = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::AsObjectSet {
                out: set,
                input: object,
            });
            set
        }
    })
}
