//! Two type-specific branches can share a target predicate and a resolver.

use oracle_ir_grammar::model::ir;

use crate::ability_spec::{one, spell_effects};
use crate::{EffectSpec, ManaColor, TargetSpecPredicate};

use super::super::chosen_characteristics::{chosen_words, word_roles};
use super::super::{Lowered, color, first_target, single_operation, single_target, target_domain};

pub(super) fn implied(modes: &[ir::Mode]) -> Option<Lowered> {
    let ((spell, spell_target), (permanent, permanent_target)) = spell_and_permanent(modes)?;
    if !matches!(spell_target.filter, ir::ObjectFilter::Any)
        || !matches!(permanent_target.filter, ir::ObjectFilter::Any)
    {
        return None;
    }
    let (spell_changes, permanent_changes) = if let (Some(spell), Some(permanent)) =
        (single_operation(spell), single_operation(permanent))
    {
        (changes_spell(spell)?, changes_permanent(permanent)?)
    } else {
        let (spell_domain, spell) = chosen_words(spell)?;
        let (permanent_domain, permanent) = chosen_words(permanent)?;
        return (spell_domain == permanent_domain
            && word_roles(changes_spell(spell)?, spell_domain)
            && word_roles(changes_permanent(permanent)?, permanent_domain))
        .then(|| crate::compiler_text_words::change_text_words(spell_domain));
    };
    let spell_color = set_color(spell_changes)?;
    (spell_color == set_color(permanent_changes)?)
        .then(|| crate::compiler::set_target_color(spell_color))
}

pub(super) fn counter_or_destroy(modes: &[ir::Mode]) -> Option<Lowered> {
    let ((spell, spell_target), (permanent, permanent_target)) = spell_and_permanent(modes)?;
    let (spell_color, spell_guarded, counter) = color_branch(spell, &spell_target.filter)?;
    let (permanent_color, permanent_guarded, destroy) =
        color_branch(permanent, &permanent_target.filter)?;
    if spell_color != permanent_color || spell_guarded != permanent_guarded {
        return None;
    }
    if !matches!(
        counter,
        ir::Operation::Counter {
            objects,
            destination: ir::MovementDestination::OwnersGraveyard(arrival),
            destination_when: None,
        } if first_target(objects) && arrival.counters.is_empty() && arrival.states.is_empty()
    ) || !matches!(
        destroy,
        ir::Operation::Destroy { objects, regeneration: true } if first_target(objects)
    ) {
        return None;
    }
    let target = if spell_guarded {
        TargetSpecPredicate::SpellOrPermanentColorConditional(spell_color)
    } else {
        TargetSpecPredicate::SpellOrPermanentColor(spell_color)
    };
    Some((
        spell_effects(
            vec![one(target)],
            vec![EffectSpec::CounterOrDestroyTarget],
            None,
        ),
        "modal.counter_spell_or_destroy_permanent",
        "stack.counter_or_zone.destroy",
    ))
}

type Branch<'a> = (&'a ir::Program, &'a ir::TargetSpec);

fn spell_and_permanent(modes: &[ir::Mode]) -> Option<(Branch<'_>, Branch<'_>)> {
    let [spell, permanent] = modes else {
        return None;
    };
    if modes
        .iter()
        .any(|mode| mode.weight != 1 || mode.requires.is_some())
    {
        return None;
    }
    let spell_target = single_target(&spell.announcement)?;
    let permanent_target = single_target(&permanent.announcement)?;
    (target_domain(spell_target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
        && target_domain(
            permanent_target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ))
    .then_some((
        (&spell.body, spell_target),
        (&permanent.body, permanent_target),
    ))
}

fn changes_spell(operation: &ir::Operation) -> Option<&[ir::Change]> {
    let ir::Operation::ChangeSpell {
        subject: ir::SpellSubject::One(object),
        changes,
    } = operation
    else {
        return None;
    };
    first_local_target(object).then_some(changes)
}

fn changes_permanent(operation: &ir::Operation) -> Option<&[ir::Change]> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
        changes,
    } = operation
    else {
        return None;
    };
    first_target(objects).then_some(changes)
}

fn set_color(changes: &[ir::Change]) -> Option<ManaColor> {
    let [
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
    ] = changes
    else {
        return None;
    };
    let [value] = colors.as_slice() else {
        return None;
    };
    let value = color(value)?;
    (value != ManaColor::Colorless).then_some(value)
}

fn color_branch<'a>(
    body: &'a ir::Program,
    filter: &ir::ObjectFilter,
) -> Option<(ManaColor, bool, &'a ir::Operation)> {
    match filter {
        ir::ObjectFilter::Color(value) => Some((color(value)?, false, single_operation(body)?)),
        ir::ObjectFilter::Any => {
            let [
                ir::Instruction::If {
                    condition:
                        ir::Condition::ObjectMatches {
                            object,
                            filter: ir::ObjectFilter::Color(value),
                        },
                    then,
                    otherwise,
                },
            ] = body.instructions.as_slice()
            else {
                return None;
            };
            if !first_local_target(object) || !otherwise.instructions.is_empty() {
                return None;
            }
            Some((color(value)?, true, single_operation(then)?))
        }
        _ => None,
    }
}

fn first_local_target(object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}
