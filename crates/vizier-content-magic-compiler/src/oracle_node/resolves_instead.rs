//! "Exile that spell instead of putting it into your graveyard as it
//! resolves", where the card only goes to exile, or then becomes plotted or
//! gains suspend (rules 608.2m, 614.6, 702.62 and 702.170).
//!
//! Work: one visit of the effect.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, ResolveInstead, SpellChange};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::{exiled_card, next_spell};

/// Where the spell goes, as the one term of an "as it resolves" effect says.
fn read(effects: &[ir::Operand]) -> Option<ResolveInstead> {
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects
    else {
        return None;
    };
    if family != "SpellEffect" || form != "AsResolves" {
        return None;
    }
    let [ir::Operand::List(actions)] = operands.as_slice() else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = actions.as_slice()
    else {
        return None;
    };
    if family != "ResolveAction" {
        return None;
    }
    if form == "ExileResolvingSpell" && operands.is_empty() {
        return Some(ResolveInstead::Exiled);
    }
    if form == "ExileResolvingSpellAndPlotIt" && operands.is_empty() {
        return Some(ResolveInstead::Plotted);
    }
    if form != "ExileResolvingSpellWithNumberCountersOfTypeAndEffects" {
        return None;
    }
    let [
        ir::Operand::Number(ir::Expr::Constant(counters)),
        ir::Operand::Vocabulary {
            family: counter_family,
            form: counter,
        },
        ir::Operand::List(gains),
    ] = operands.as_slice()
    else {
        return None;
    };
    (counter_family == "CounterType" && counter == "TimeCounter" && gains_suspend(gains))
        .then(|| u16::try_from(*counters).ok().filter(|count| *count > 0))
        .flatten()
        .map(ResolveInstead::Suspended)
}

/// "If the exiled card doesn't have suspend, it gains suspend."
fn gains_suspend(gains: &[ir::Operand]) -> bool {
    matches!(gains, [ir::Operand::Term { family, form, operands }]
        if family == "ExiledCardEffect"
            && form == "AddAbilityIfItDoesntHaveIt"
            && matches!(operands.as_slice(), [ir::Operand::Ability(ability)]
                if exiled_card::suspend(ability)))
}

/// Record where the spell of the event goes as it resolves. `None` is
/// another effect.
pub(super) fn effect_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subject: &ir::EffectSubject,
    effects: &[ir::Operand],
) -> Option<Lowered<()>> {
    let instead = read(effects)?;
    let ir::EffectSubject::Objects(ir::ObjectSet::One(object @ ir::ObjectRef::EventSubject)) =
        subject
    else {
        return None;
    };
    Some(record(lowering, scope, operation, object, instead))
}

fn record(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    object: &ir::ObjectRef,
    instead: ResolveInstead,
) -> Lowered<()> {
    let spell = lowering.field("subject", |lowering| {
        next_spell::changed_spell(lowering, scope, object)
    })?;
    if matches!(instead, ResolveInstead::Suspended(_)) {
        exiled_card::companion(lowering, scope, operation)?;
    }
    scope.emitter.push(Operation::ChangeSpell {
        inputs: vec![spell],
        next: None,
        changes: vec![SpellChange::ResolvesInstead(instead)],
    });
    Ok(())
}
