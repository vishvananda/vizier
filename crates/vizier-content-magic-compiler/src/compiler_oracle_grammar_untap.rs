//! Bind untap restrictions to the affected object and the correct untap step.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{activated_effects, one, spell_effects};
use crate::{
    EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword, ReplacementEffectSpec,
    TargetSpecPredicate,
};

use super::{
    Lowered, Source, activation, entry_target::opponent_permanent, first_target, is_source_entry,
    single_target, spell_program, target_domain, target_move,
};

pub(super) fn source_next(operation: &ir::Operation) -> bool {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
        duration: ir::Duration::DuringNextUntapStep(ir::PlayerRef::AbilityController),
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::UntapStep {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            behavior: ir::UntapBehavior::Skip,
        })]
    )
}

fn target_duration(operation: &ir::Operation) -> Option<&ir::Duration> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation,
    } = operation
    else {
        return None;
    };
    let [
        ir::Change::Rule(ir::RuleChange::UntapStep {
            players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
            behavior: ir::UntapBehavior::Skip,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    let timing_matches = matches!(
        (duration, evaluation),
        (
            ir::Duration::DuringControllersNextUntapStep,
            ir::EffectEvaluation::Snapshot
        ) | (
            ir::Duration::WhileMatches { .. },
            ir::EffectEvaluation::LiveObjects
        )
    );
    (timing_matches && first_target(objects) && matches!(object.as_ref(), ir::ObjectRef::Affected))
        .then_some(duration)
}

fn taps_target(operation: &ir::Operation) -> bool {
    matches!(operation, ir::Operation::SetTapped { objects, tapped: true } if first_target(objects))
}

fn restriction() -> EffectSpec {
    EffectSpec::ReplacementEffect(ReplacementEffectSpec::UntapDuringControllersUntapStep {
        recipient: EffectRecipient::Target,
    })
}

fn tap_and_restrict() -> Vec<EffectSpec> {
    vec![
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::Target,
        },
        restriction(),
    ]
}

fn permanent_filter(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::{AttackDefenders, ObjectFilter as Filter, PlayerRef, PlayerSet};
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    if let Filter::AllOf(filters) = &target.filter
        && filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::AttackingDefender(defender)
                    if matches!(defender.as_ref(),
                        AttackDefenders::Players(PlayerSet::One(PlayerRef::AbilityController)))
            )
        })
        && filters.iter().any(|filter| {
            matches!(filter, Filter::Not(inner)
            if matches!(inner.as_ref(), Filter::HasKeyword(keyword)
                if super::super::keywords::granted_flag(keyword) == Some(GrantedKeyword::Flying)))
        })
    {
        return Some(TargetSpecPredicate::AttackingSourceControllerCreature {
            excluded_keywords: vec![GrantedKeyword::Flying],
        });
    }
    spell_program::creature_filter(target)
        .or_else(|| target_move::destruction_filter(&target.filter))
}

pub(super) fn spell(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{Duration, Instruction::Effect};
    let [
        Effect { operation: tap, .. },
        Effect {
            operation: skip, ..
        },
    ] = instructions
    else {
        return None;
    };
    if !taps_target(tap)
        || !matches!(
            target_duration(skip)?,
            Duration::DuringControllersNextUntapStep
        )
    {
        return None;
    }
    let target = permanent_filter(single_target(announcement)?)?;
    Some((
        spell_effects(vec![one(target)], tap_and_restrict(), None),
        "spell.tap_target_next_step_restriction",
        crate::compiler_tap_next_untap::MECHANIC,
    ))
}

pub(super) fn source_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Duration, Instruction::Effect};
    if !is_source_entry(event) {
        return None;
    }
    let (skip, tap) = match body.instructions.as_slice() {
        [
            Effect {
                operation: skip, ..
            },
        ] => (skip, false),
        [
            Effect { operation: tap, .. },
            Effect {
                operation: skip, ..
            },
        ] if taps_target(tap) => (skip, true),
        _ => return None,
    };
    if !matches!(
        target_duration(skip)?,
        Duration::DuringControllersNextUntapStep
    ) {
        return None;
    }
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let predicate = opponent_permanent(&target.filter)?;
    let TargetSpecPredicate::OpponentPermanentTypes(types) = &predicate else {
        return None;
    };
    let [crate::PermanentType::Creature | crate::PermanentType::Land] = types.as_slice() else {
        return None;
    };
    let (effects, syntax, mechanic) = if tap {
        let mechanic = if source.label == Some("Cold Breath") {
            "untap.tap_target_next_step_restriction.cold_breath"
        } else if source
            .clause
            .is_some_and(|clause| clause.contains(". It doesn't untap"))
        {
            crate::compiler_tap_next_untap::MECHANIC
        } else {
            "untap.tap_target_next_step_restriction.named_target"
        };
        (
            tap_and_restrict(),
            "trigger.source_enters_tap_target_next_untap",
            mechanic,
        )
    } else {
        (
            vec![restriction()],
            "trigger.source_enters_target_next_untap",
            "untap.target_next_step_restriction",
        )
    };
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, effects);
    let crate::AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(one(predicate));
    Some((ast, syntax, mechanic))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Duration, Instruction::Effect, ObjectFilter, ObjectRef};
    let (effects, duration, syntax, mechanic) = match body.instructions.as_slice() {
        [
            Effect {
                operation: skip, ..
            },
        ] if matches!(
            target_duration(skip)?,
            Duration::DuringControllersNextUntapStep
        ) =>
        {
            (
                vec![restriction()],
                None,
                "activated.restrict_untap_next_step",
                "untap.target_next_step_restriction",
            )
        }
        [
            Effect { operation: tap, .. },
            Effect {
                operation: skip, ..
            },
        ] if taps_target(tap) => match target_duration(skip)? {
            Duration::DuringControllersNextUntapStep => (
                tap_and_restrict(),
                None,
                "activated.tap_target_next_step_restriction",
                crate::compiler_tap_next_untap::MECHANIC,
            ),
            Duration::WhileMatches {
                object: ObjectRef::Source,
                filter: ObjectFilter::Tapped,
            } => (
                tap_and_restrict(),
                Some(EffectDuration::WhileSourceRemainsTapped),
                "activated.tap_and_restrict_untap_step",
                "untap.target_step_restriction",
            ),
            _ => return None,
        },
        _ => return None,
    };
    let activation = activation::fixed_activation(cost, limits)?;
    let target = permanent_filter(single_target(announcement)?)?;
    Some((
        activated_effects(activation, vec![one(target)], effects, duration),
        syntax,
        mechanic,
    ))
}
