//! Bind a tap-state change to the modifier's target or selected set.

use oracle_ir_grammar::model::ir;

use super::super::{Lowered, Source, activation, first_target, single_target, spell, unannounced};
use crate::{AbilityAst, EffectRecipient, EffectSpec};

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, Operation};
    let [
        Effect {
            operation: first,
            result,
        },
        Effect {
            operation: second, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let tap_first = matches!(first, Operation::SetTapped { .. });
    let (modifier, tap) = if tap_first {
        (second, first)
    } else {
        (first, second)
    };
    let Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(affected),
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
        ..
    } = modifier
    else {
        return None;
    };
    let Operation::SetTapped { objects, tapped } = tap else {
        return None;
    };
    if tap_first && *tapped {
        return None;
    }
    let (effect, mechanic) =
        if single_target(announcement).is_some() && first_target(affected) && first_target(objects)
        {
            let mechanic = if tap_first {
                "continuous.untap_then_target_modifier"
            } else if source.clause.is_some_and(|clause| {
                clause.contains("Tap that creature.") || clause.contains("Untap that creature.")
            }) {
                "continuous.target_modifier_then_set_that_creature_tapped"
            } else {
                "continuous.target_modifier_then_set_tapped"
            };
            (
                EffectSpec::SetTapped {
                    tapped: *tapped,
                    recipient: EffectRecipient::Target,
                },
                mechanic,
            )
        } else if !tap_first
            && unannounced(announcement)
            && !*tapped
            && controlled_creature_set(affected)
            && (controlled_creature_set(objects)
                || matches!(objects, ir::ObjectSet::Affected(binding) if binding.0 == result.0))
        {
            let mechanic = if source
                .clause
                .is_some_and(|clause| clause.contains("Untap those creatures."))
            {
                "continuous.controlled_modifier_then_untap_those_creatures"
            } else {
                "continuous.controlled_modifier_then_untap"
            };
            (
                EffectSpec::SetChosenObjectsTapped {
                    tapped: Some(false),
                    selector: Some(crate::compiler_object_set::creature_selector(
                        None,
                        Some(EffectRecipient::AbilityController),
                    )),
                    combat_roles: Vec::new(),
                    restrict_next_untap: false,
                },
                mechanic,
            )
        } else {
            return None;
        };
    let (AbilityAst::SpellEffects(mut spec), _, _) =
        spell(announcement, modifier, reminder, source)?
    else {
        return None;
    };
    let syntax = if tap_first {
        spec.effects.insert(0, effect);
        "spell.untap_then_modifier"
    } else {
        spec.effects.push(effect);
        "spell.modifier_then_set_tapped"
    };
    crate::compiler_modifier_tap::supported(&spec).then_some((
        AbilityAst::SpellEffects(spec),
        syntax,
        mechanic,
    ))
}

fn controlled_creature_set(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        } if activation::controlled_creatures(filter)
    )
}
