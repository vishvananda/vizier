//! "When you spend this mana to cast a Dragon creature spell, it enters with
//! an additional +1/+1 counter on it and gains hexproof until your next
//! turn": the terms that an effect puts on the spell of an event. The counter
//! is a record on the spell (rule 614.1c). The ability is a continuous effect
//! on the spell, which also applies to the permanent (rule 400.7a).
//!
//! Work: one visit of each term.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CounterKind, Operation, SpellChange};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::next_spell;

/// One term that this reader takes.
enum Term<'a> {
    PlusOneCounter,
    Gains(&'a ir::Operand, &'a ir::Operand),
}

fn term(effect: &ir::Operand) -> Option<Term<'_>> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect
    else {
        return None;
    };
    if family != "SpellEffect" {
        return None;
    }
    match (form.as_str(), operands.as_slice()) {
        ("EntersWithACounter", [counter]) if next_spell::one_plus_one(counter) => {
            Some(Term::PlusOneCounter)
        }
        ("AddAbilityUntil", [ability, duration]) => Some(Term::Gains(ability, duration)),
        _ => None,
    }
}

/// `None` is another effect.
pub(super) fn effect_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
) -> Option<Lowered<()>> {
    let ir::EffectSubject::Objects(ir::ObjectSet::One(object @ ir::ObjectRef::EventSubject)) =
        subject
    else {
        return None;
    };
    let terms: Option<Vec<_>> = effects.iter().map(term).collect();
    let terms = terms?;
    let mut counter = false;
    let mut gains = Vec::new();
    for term in terms {
        match term {
            Term::PlusOneCounter if !counter => counter = true,
            Term::Gains(ir::Operand::Ability(ability), ir::Operand::Duration(until)) => {
                gains.push(ir::Change::Continuing {
                    changes: vec![ir::Change::GrantAbility(ability.clone())],
                    until: until.clone(),
                });
            }
            Term::PlusOneCounter | Term::Gains(..) => return None,
        }
    }
    Some(record(lowering, scope, operation, object, counter, &gains))
}

fn record(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    object: &ir::ObjectRef,
    counter: bool,
    gains: &[ir::Change],
) -> Lowered<()> {
    let subject = ir::SpellSubject::One(object.clone());
    if counter {
        let spell = lowering.field("subject", |lowering| {
            next_spell::changed_spell(lowering, scope, object)
        })?;
        scope.emitter.push(Operation::ChangeSpell {
            inputs: vec![spell],
            next: None,
            changes: vec![SpellChange::EntersWithCounters {
                kind: CounterKind::PlusOnePlusOne,
                count: 1,
            }],
        });
    }
    for gain in gains {
        next_spell::lower(
            lowering,
            scope,
            operation,
            &subject,
            std::slice::from_ref(gain),
        )?;
    }
    Ok(())
}
