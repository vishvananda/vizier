//! "Target spell or nonland permanent": one target slot over two kinds of
//! object (rule 115.1). The IR writes it as two implied modes, or as one
//! target whose filter names either kind, which is read as the same two
//! modes. Each mode is lowered on its own. When they differ only in what may
//! be targeted, they are one body whose target keeps a predicate for each
//! kind.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::ObjectPredicate;

use super::{Frame, NodeBody, lower_mode};
use crate::TargetSpecPredicate;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{filter, targets};

/// `None` is a mode selection of another kind.
pub(super) fn lower(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    selection: &ir::ModeSelection,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    let [first, second] = selection.options.as_slice() else {
        return None;
    };
    if !matches!(selection.mechanism, ir::ModeMechanism::Implied)
        || !announcement.targets.is_empty()
        || !program.instructions.is_empty()
        || !one_of_them(selection)
    {
        return None;
    }
    let targets = [
        targets::single_target(&first.announcement)?,
        targets::single_target(&second.announcement)?,
    ];
    let kinds = targets.map(|target| {
        (
            targets::target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack),
            targets::target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            ),
        )
    });
    let (spell, permanent) = match kinds {
        [(true, _), (_, true)] => (0, 1),
        [(_, true), (true, _)] => (1, 0),
        _ => return None,
    };
    let modes = [first, second];
    Some(join(
        lowering,
        frame,
        selection,
        (modes[spell], targets[spell]),
        (modes[permanent], targets[permanent]),
    ))
}

/// `None` is an announcement of another shape.
pub(super) fn lower_union(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    let target = targets::single_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Object(_)) {
        return None;
    }
    let (spell_filter, permanent_filter) = either_kind(&target.filter)?;
    let mode = |domain: ir::ObjectDomain, filter: ir::ObjectFilter| {
        let mut one = target.clone();
        one.kind = ir::TargetKind::Object(domain);
        one.filter = filter;
        ir::Mode {
            announcement: ir::Announcement {
                targets: vec![one],
                modes: None,
            },
            body: program.clone(),
            weight: 1,
            requires: None,
        }
    };
    let spell = mode(ir::ObjectDomain::spell(), spell_filter);
    let permanent = mode(ir::ObjectDomain::permanent(), permanent_filter);
    Some(join(
        lowering,
        frame,
        announcement,
        (&spell, &spell.announcement.targets[0]),
        (&permanent, &permanent.announcement.targets[0]),
    ))
}

/// The filter of each kind, for "a spell, or a permanent of these", with the
/// terms that both kinds share.
fn either_kind(filter: &ir::ObjectFilter) -> Option<(ir::ObjectFilter, ir::ObjectFilter)> {
    use ir::ObjectFilter as F;
    let terms = if let F::AllOf(terms) = filter {
        terms.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut either = None;
    let mut shared = Vec::new();
    for term in terms {
        if let F::AnyOf(kinds) = term
            && either.is_none()
            && let [first, second] = kinds.as_slice()
        {
            either = Some((first, second));
        } else {
            shared.push(term.clone());
        }
    }
    let (first, second) = either?;
    let spell = |kind: &F| matches!(kind, F::OnStack(ir::StackTrait::Spell));
    let permanent = if spell(first) {
        second
    } else if spell(second) {
        first
    } else {
        return None;
    };
    let members = if let F::AllOf(members) = permanent {
        members.as_slice()
    } else {
        std::slice::from_ref(permanent)
    };
    let battlefield = |member: &F| {
        matches!(
            member,
            F::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        )
    };
    if members.iter().filter(|member| battlefield(member)).count() != 1 {
        return None;
    }
    let mut own = shared.clone();
    for member in members {
        if !battlefield(member) {
            own.push(member.clone());
        }
    }
    let joined = |mut terms: Vec<F>| {
        if terms.len() > 1 {
            F::AllOf(terms)
        } else {
            terms.pop().unwrap_or(F::Any)
        }
    };
    Some((joined(shared), joined(own)))
}

/// Exactly one of the options, with no rule of its own.
fn one_of_them(selection: &ir::ModeSelection) -> bool {
    selection.budget.is_none()
        && matches!(
            selection.count,
            ir::ModeCount {
                minimum: ir::Expr::Constant(1),
                maximum: ir::Expr::Constant(1)
            }
        )
        && matches!(
            selection.rules,
            ir::ModeRules {
                availability: ir::ModeAvailability::Any,
                acceptance: ir::ModeAcceptance::Required,
                targets: ir::ModeTargetPolicy::MayShare,
                repetition: ir::ModeRepetition::OnceEach,
                surcharge: None
            }
        )
}

fn join<N: serde::Serialize>(
    lowering: &mut Lowering,
    frame: Frame,
    node: &N,
    (spell_mode, spell_target): (&ir::Mode, &ir::TargetSpec),
    (permanent_mode, permanent_target): (&ir::Mode, &ir::TargetSpec),
) -> Lowered<NodeBody> {
    let mut spell = lower_mode(lowering, frame, spell_mode)?;
    let mut permanent = lower_mode(lowering, frame, permanent_mode)?;
    let (spell_predicate, spell_inputs) = predicate(lowering, spell_target)?;
    let (permanent_predicate, permanent_inputs) = predicate(lowering, permanent_target)?;
    // The catalog admits a spell predicate that reads recorded qualities
    // alone.
    if !filter::spell_quality(&spell_predicate) || filter::reads_adventure(&spell_predicate) {
        return Err(lowering.refuse(
            "TargetSpec",
            spell_target,
            NodeCapability::Engine("target predicate"),
        ));
    }
    let inputs = if spell_inputs.is_empty() || spell_inputs == permanent_inputs {
        permanent_inputs
    } else if permanent_inputs.is_empty() {
        spell_inputs
    } else {
        return Err(lowering.refuse(
            "TargetSpec",
            node,
            NodeCapability::Engine("different operands for each kind of one target"),
        ));
    };
    let (Some(spell_spec), Some(permanent_spec)) = (spell.targets.pop(), permanent.targets.pop())
    else {
        return Err(lowering.refuse(
            "TargetSpec",
            node,
            NodeCapability::Engine("one target slot over two kinds of object"),
        ));
    };
    let union = TargetSpecPredicate::SpellOrPermanentMatching {
        spell: Box::new(spell_predicate),
        permanent: Box::new(permanent_predicate),
        inputs,
    };
    let mut joined = spell_spec.clone();
    joined.predicate = union.clone();
    let mut other = permanent_spec;
    other.predicate = union;
    // Both modes must have lowered to one program over one target.
    if joined != other || spell != permanent || !permanent.targets.is_empty() {
        return Err(lowering.refuse(
            "TargetSpec",
            node,
            NodeCapability::Engine("a different operation for each kind of one target"),
        ));
    }
    permanent.targets.push(joined);
    Ok(permanent)
}

/// The predicate of one kind, and the values its atoms read.
fn predicate(
    lowering: &mut Lowering,
    target: &ir::TargetSpec,
) -> Lowered<(ObjectPredicate, Vec<crate::TargetSpecPredicateInput>)> {
    let lowered = filter::lower_target_reading(
        lowering,
        &mut Scope::default(),
        targets::target_reads(&target.kind),
        &target.filter,
    )?;
    let inputs = targets::target_inputs(lowered.inputs);
    let (None, Some(inputs)) = (lowered.zone, inputs) else {
        return Err(lowering.refuse(
            "TargetSpec",
            target,
            NodeCapability::Engine("target predicate"),
        ));
    };
    // A filter that adds no condition accepts every object of its kind.
    Ok((
        lowered
            .predicate
            .unwrap_or_else(|| ObjectPredicate::All(Vec::new())),
        inputs,
    ))
}
