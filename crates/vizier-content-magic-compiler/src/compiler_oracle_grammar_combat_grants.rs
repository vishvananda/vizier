//! Combat and cast observations that place counters or register continuous grants.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::compiler::oracle_grammar::keywords;
use crate::{
    AbilityAst, CounterKind, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    SourceTapCondition, TriggerControllerScope, TriggerStep,
};

use super::super::{
    Lowered, Source, aura, counters, observed_pump, single_announced_target, spell, unannounced,
};

use ir::{EventSpec, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
    source: Source<'_>,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    if super::super::source_combat_triggers::battalion_event(event) {
        return battalion(announcement, operation, source);
    }
    if let Some(lowered) = step_keyword(event, announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = source_attack_keyword(event, announcement, operation) {
        return Some(lowered);
    }
    if host.is_some_and(aura::Host::creature)
        && let Some(lowered) = attached_combat_keyword(event, announcement, operation)
    {
        return Some(lowered);
    }
    let (objects, kind, amount) = counters::placement(operation)?;
    let labelled = |word| source.clause.is_some_and(|clause| clause.starts_with(word));
    match (event, objects) {
        (EventSpec::AnyOf(events), ObjectSet::One(ObjectRef::Source))
            if unannounced(announcement) && observed_pump::cast_or_copy(events) && amount > 0 =>
        {
            crate::compiler_triggers::magecraft::trigger(
                vec![counters::effect(kind, amount, EffectRecipient::Source)],
                None,
                labelled("Magecraft — "),
            )
        }
        (
            EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: PlayerSet::One(PlayerRef::AbilityController),
                spells: ObjectFilter::AllOf(filters),
            },
            objects,
        ) if super::super::first_target(objects) && amount > 0 => {
            let target = single_announced_target(announcement)?;
            crate::compiler_triggers::repartee::trigger(
                vec![observed_pump::targeted_spell_type(filters)?],
                vec![crate::ability_spec::one(counters::target_filter(target)?)],
                vec![counters::effect(kind, amount, EffectRecipient::Target)],
                None,
                labelled("Repartee — "),
            )
        }
        (EventSpec::WithOtherObject { event, object }, ObjectSet::One(ObjectRef::EventOther))
            if unannounced(announcement)
                && host.is_some_and(aura::Host::creature)
                && kind == CounterKind::PlusOnePlusOne
                && amount == 1
                && attached_to_source(object) =>
        {
            let EventSpec::ZoneChange {
                from: Some(ir::EventZone::Battlefield),
                to: ir::EventZone::Graveyard,
                objects: ObjectFilter::AllOf(filters),
            } = event.as_ref()
            else {
                return None;
            };
            attached_to_source(counters::damage_history(filters)?).then(|| (
                crate::compiler_triggers::attached_damage_history::attached_damage_history_counter(),
                "trigger.attached_damage_history_counter",
                "trigger.attached_damage_history_counter",
            ))
        }
        _ => None,
    }
}

fn source_attack_keyword(
    event: &EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        }
    ) {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    if !super::super::first_target(objects) {
        return None;
    }
    let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    let keyword = keywords::granted_flag(keyword)?;
    let target = counters::target_filter(single_announced_target(announcement)?)?;
    let (mut ast, _, _) = crate::compiler_goad::source_attacks_goad(target);
    let AbilityAst::TriggeredEffects {
        effects, duration, ..
    } = &mut ast
    else {
        return None;
    };
    *effects = vec![EffectSpec::GrantKeyword {
        keyword,
        recipient: EffectRecipient::Target,
    }];
    *duration = Some(EffectDuration::UntilEndOfTurn);
    Some((
        ast,
        "trigger.source_attacks_grant_keyword",
        "continuous.grant_keyword",
    ))
}

fn attached_combat_keyword(
    event: &EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    use ir::{BlockRole, Change, EffectSubjects, PairEvent};
    let EventSpec::AnyOf(events) = event else {
        return None;
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    let role = |event: &EventSpec| match event {
        EventSpec::Pair {
            event,
            objects: ObjectFilter::SameObject(attachment),
            others: ObjectFilter::CardType(CardType::Creature),
        } if attached_to_source(attachment) => Some(*event),
        _ => None,
    };
    if !unannounced(announcement)
        || !matches!(
            (role(first)?, role(second)?),
            (PairEvent::Blocks, PairEvent::BecomesBlockedBy)
                | (PairEvent::BecomesBlockedBy, PairEvent::Blocks)
        )
    {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::BlockPair(BlockRole::Other))),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [Change::GrantKeyword(keyword)] = changes.as_slice() else {
        return None;
    };
    Some(
        crate::compiler_triggers::attached_combat_other_keyword::attached_combat_other_keyword(
            keywords::granted_flag(keyword)?,
        ),
    )
}

fn step_keyword(
    event: &EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<Lowered> {
    use ir::{Change, EffectSubjects, TurnPoint};

    let EventSpec::Turn {
        point,
        players: PlayerSet::One(PlayerRef::AbilityController),
    } = event
    else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        affected: EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
        source: ObjectRef::Source,
    } = operation
    else {
        return None;
    };
    let step = match point {
        TurnPoint::CombatBegins => TriggerStep::BeginningOfCombat,
        TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
        _ => return None,
    };
    let duration = match duration {
        ir::Duration::EndOfCombat => EffectDuration::UntilEndOfCombat,
        ir::Duration::EndOfTurn => EffectDuration::UntilEndOfTurn,
        ir::Duration::UntilNext {
            point: TurnPoint::UpkeepBegins,
            players: PlayerSet::One(PlayerRef::AbilityController),
        } => EffectDuration::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        },
        _ => return None,
    };
    let keyword = match changes.as_slice() {
        [Change::GrantKeyword(keyword)] => keywords::granted_flag(keyword)?,
        [Change::GrantAbility(granted)]
            if matches!(
                granted.as_ref(),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Banding,
                    amount: None,
                    cost: None,
                    filter: None
                }
            ) =>
        {
            GrantedKeyword::Banding
        }
        _ => return None,
    };
    let (recipient, targets) =
        if matches!(objects, ObjectSet::One(ObjectRef::Source)) && unannounced(announcement) {
            (EffectRecipient::Source, Vec::new())
        } else if super::super::first_target(objects) {
            (
                EffectRecipient::Target,
                vec![crate::ability_spec::one(counters::target_filter(
                    single_announced_target(announcement)?,
                )?)],
            )
        } else {
            return None;
        };
    Some((
        AbilityAst::TriggeredEffects {
            trigger: Box::new(crate::ability_spec::step_trigger_spec(
                step,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            )),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets,
            mode_choice: None,
            effects: vec![EffectSpec::GrantKeyword { keyword, recipient }],
            duration: Some(duration),
        },
        "trigger.step_grant_keyword",
        "continuous.grant_keyword",
    ))
}

fn battalion(
    announcement: &ir::Announcement,
    operation: &Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    let (targets, effects, duration) = if unannounced(announcement) {
        let (ObjectSet::One(ObjectRef::Source), kind, amount) = counters::placement(operation)?
        else {
            return None;
        };
        (amount > 0).then_some(())?;
        (
            Vec::new(),
            vec![counters::effect(kind, amount, EffectRecipient::Source)],
            None,
        )
    } else {
        let (AbilityAst::SpellEffects(spell), _, _) = spell(announcement, operation, false, source)
            .filter(|(_, syntax, _)| *syntax == "spell.target_cant_block_this_turn")
            .or_else(|| {
                super::super::damage::spell(super::super::single_target(announcement)?, operation)
            })?
        else {
            return None;
        };
        (spell.targets, spell.effects, spell.duration)
    };
    let (syntax, mechanic) = super::super::source_combat_triggers::battalion_labels(source);
    Some((
        crate::compiler_triggers::battalion::trigger(targets, effects, duration),
        syntax,
        mechanic,
    ))
}

fn attached_to_source(object: &ObjectRef) -> bool {
    matches!(object, ObjectRef::AttachedTo(inner) if matches!(inner.as_ref(), ObjectRef::Source))
}
