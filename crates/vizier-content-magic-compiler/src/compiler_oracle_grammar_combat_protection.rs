//! Ordered combat protection with a resolution-time snapshot of the combatants.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, unannounced};
use super::damage_replacement;
use ir::{
    Change, DamageEvent, DamageKind, DamageRecipients, Duration, EffectEvaluation, EffectSubjects,
    EventChange, EventZone, Instruction::Effect, ObjectFilter as Filter, ObjectKind, ObjectRef,
    ObjectSet, Operation, PlayerRef, PlayerSet, ReplacementLimit, RuleChange, UntapBehavior,
    ZoneScope,
};

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: true,
                },
            ..
        },
        Effect {
            operation: shield, ..
        },
        Effect {
            operation: freeze, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (unannounced(announcement)
        && battlefield_filter(objects).is_some_and(blocking_creatures)
        && prevents_all_combat_damage(shield)
        && skips_combatants_next_untap(freeze))
    .then(crate::compiler_combat_protection::combat_participants_protection)
}

fn prevents_all_combat_damage(operation: &Operation) -> bool {
    // The shared shield matcher also requires end-of-turn duration and a
    // damage occurrence grouped by source and recipient.
    matches!(
        damage_replacement(operation),
        Some((
            DamageEvent {
                source_kind: ObjectKind::Any,
                sources: Filter::Any,
                recipients: DamageRecipients::Any,
                kind: DamageKind::Combat,
                ..
            },
            ReplacementLimit::UntilExpired,
            EventChange::PreventDamage(ir::DamagePrevention::All),
        ))
    )
}

fn skips_combatants_next_untap(operation: &Operation) -> bool {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: Duration::DuringControllersNextUntapStep,
        evaluation: EffectEvaluation::Snapshot,
    } = operation
    else {
        return false;
    };
    let Some(Filter::AnyOf(roles)) = battlefield_filter(objects) else {
        return false;
    };
    let [first, second] = roles.as_slice() else {
        return false;
    };
    ((attacking_creatures(first) && blocking_creatures(second))
        || (blocking_creatures(first) && attacking_creatures(second)))
        && matches!(
            changes.as_slice(),
            [Change::Rule(RuleChange::UntapStep {
                players: PlayerSet::One(PlayerRef::ControllerOf(object)),
                behavior: UntapBehavior::Skip,
            })] if matches!(object.as_ref(), ObjectRef::Affected)
        )
}

fn battlefield_filter(objects: &ObjectSet) -> Option<&Filter> {
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    Some(filter)
}

fn attacking_creatures(filter: &Filter) -> bool {
    creature_role(filter).is_some_and(|role| matches!(role, Filter::Attacking))
}

fn blocking_creatures(filter: &Filter) -> bool {
    creature_role(filter).is_some_and(|role| matches!(role, Filter::Blocking))
}

fn creature_role(filter: &Filter) -> Option<&Filter> {
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    match filters.as_slice() {
        [Filter::CardType(CardType::Creature), role]
        | [role, Filter::CardType(CardType::Creature)] => Some(role),
        _ => None,
    }
}
