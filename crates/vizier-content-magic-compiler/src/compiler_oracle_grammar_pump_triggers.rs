//! Fixed temporary stat effects attached to combat, cast and entry events.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{EffectDuration, EffectRecipient, EffectSpec, NumberExpr};

use super::{
    Lowered, Source, first_target, is_source_entry, single_target, spell_program, unannounced,
};

#[path = "compiler_oracle_grammar_fixed_group_triggers.rs"]
mod fixed_group_triggers;

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Duration, EventSpec, ObjectEvent, ObjectFilter, ObjectRef, ObjectSet};
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    if matches!(duration, Duration::EndOfTurn)
        && is_source_entry(event)
        && unannounced(announcement)
        && let Some((controller, exclude_source)) = creature_set_scope(objects)
        && let Some(lowered) = entry_set_pump(changes, controller, exclude_source)
    {
        return Some(lowered);
    }
    if matches!(duration, Duration::EndOfTurn)
        && is_source_entry(event)
        && first_target(objects)
        && let Some(lowered) = entry_target_keyword(single_target(announcement)?, changes)
    {
        return Some(lowered);
    }
    if matches!(duration, Duration::EndOfTurn)
        && matches!(
            event,
            EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            }
        )
        && first_target(objects)
        && let Some(lowered) = attack_target_keyword(single_target(announcement)?, changes)
    {
        return Some(lowered);
    }
    if matches!(duration, Duration::EndOfTurn)
        && unannounced(announcement)
        && let Some(lowered) = fixed_group_triggers::lower(event, objects, changes)
    {
        return Some(lowered);
    }
    if let [ir::Change::Pump { power, toughness }] = changes.as_slice()
        && matches!(duration, Duration::EndOfTurn)
        && unannounced(announcement)
        && let Some(lowered) = super::combat_count_pump::lower(event, objects, power, toughness)
    {
        return Some(lowered);
    }
    if let [ir::Change::Pump { power, toughness }] = changes.as_slice()
        && matches!(duration, Duration::EndOfTurn)
        && let Some(lowered) = counted_trigger(event, announcement, objects, power, toughness)
    {
        return Some(lowered);
    }
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if matches!(duration, Duration::EndOfTurn) && is_source_entry(event) && first_target(objects) {
        let target = spell_program::creature_filter(single_target(announcement)?)?;
        return Some(crate::compiler_triggers::enters_pump_target::entry_pump(
            target, *power, *toughness,
        ));
    }
    if !unannounced(announcement) || !matches!(objects, ObjectSet::One(ObjectRef::Source)) {
        return None;
    }
    let (power, toughness) = (
        NumberExpr::Constant(*power),
        NumberExpr::Constant(*toughness),
    );
    if matches!(duration, Duration::EndOfTurn)
        && let Some(lowered) =
            super::observed_pump::fixed(event, power.clone(), toughness.clone(), source)
    {
        return Some(lowered);
    }
    match (event, duration) {
        (event, Duration::EndOfTurn) if super::source_combat_triggers::battalion_event(event) => {
            let (syntax, mechanic) = super::source_combat_triggers::battalion_labels(source);
            Some((
                crate::compiler_triggers::battalion::trigger(
                    Vec::new(),
                    vec![EffectSpec::Pump {
                        power,
                        toughness,
                        recipient: EffectRecipient::Source,
                    }],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                syntax,
                mechanic,
            ))
        }
        (
            EventSpec::Object {
                event: ObjectEvent::BecomesBlocked,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            Duration::EndOfTurn,
        ) => Some(crate::compiler_triggers::source_becomes_blocked_pump(
            power, toughness,
        )),
        (
            EventSpec::Object {
                event: ObjectEvent::Blocks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            Duration::EndOfTurn,
        ) => Some(crate::compiler_triggers::source_blocks_pump(
            power, toughness,
        )),
        (EventSpec::AnyOf(events), Duration::EndOfTurn) if blocks_or_blocked(events) => Some((
            crate::compiler_triggers::source_combat_block_pump(power, toughness),
            "trigger.source_combat_block_pump",
            "modify.source_power_toughness_combat_block_eot",
        )),
        (
            EventSpec::Pair {
                event: ir::PairEvent::Blocks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
                others: ObjectFilter::AllOf(filters),
            },
            Duration::EndOfTurn,
        ) => {
            let ([
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::HasKeyword(keyword),
            ]
            | [
                ObjectFilter::HasKeyword(keyword),
                ObjectFilter::CardType(CardType::Creature),
            ]) = filters.as_slice()
            else {
                return None;
            };
            Some(crate::compiler_triggers::source_blocks_keyword_pump(
                super::super::keywords::granted_flag(keyword)?,
                power,
                toughness,
            ))
        }
        (
            EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            Duration::EndOfTurn,
        ) => Some((
            crate::compiler_triggers::source_combat_pump::source_attack_pump(power, toughness),
            "trigger.source_attacks_pump",
            "modify.source_power_toughness_combat_attack_eot",
        )),
        (
            EventSpec::Object {
                event: ObjectEvent::AttacksAndIsNotBlocked,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            Duration::EndOfCombat | Duration::EndOfTurn,
        ) => Some(
            crate::compiler_triggers::unblocked_pump_turn::unblocked_pump(
                power,
                toughness,
                matches!(duration, Duration::EndOfCombat),
            ),
        ),
        (
            EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                spells: ObjectFilter::AnyOf(types),
            },
            Duration::EndOfTurn,
        ) if matches!(
            types.as_slice(),
            [
                ObjectFilter::CardType(CardType::Instant),
                ObjectFilter::CardType(CardType::Sorcery)
            ]
        ) =>
        {
            Some(crate::compiler_triggers::spell_cast_pump::source_pump(
                EffectSpec::Pump {
                    power,
                    toughness,
                    recipient: EffectRecipient::Source,
                },
            ))
        }
        (
            EventSpec::Player {
                event: ir::PlayerEvent::EntersUnderControl,
                players: ir::PlayerSet::All,
                objects: Some(ObjectFilter::AllOf(filters)),
            },
            Duration::EndOfTurn,
        ) if !source.text.contains("Alliance — ") && other_controlled_creatures(filters) => {
            Some((
                crate::compiler_triggers::alliance::entry_trigger(
                    Vec::new(),
                    vec![EffectSpec::Pump {
                        power,
                        toughness,
                        recipient: EffectRecipient::Source,
                    }],
                    Some(EffectDuration::UntilEndOfTurn),
                ),
                "trigger.other_controlled_creature_entry",
                "trigger.other_controlled_creature_entry",
            ))
        }
        (event, Duration::EndOfTurn) => {
            let (filter, scope) = super::cast_observers::cast_filter(event)?;
            Some((
                crate::compiler_triggers::spell_cast_pump::until_end_of_turn(
                    filter,
                    scope,
                    EffectSpec::Pump {
                        power,
                        toughness,
                        recipient: EffectRecipient::Source,
                    },
                ),
                "trigger.spell_cast_source_pump",
                "trigger.spell_cast_source_pump",
            ))
        }
        _ => None,
    }
}

fn counted_trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    power: &ir::Expr,
    toughness: &ir::Expr,
) -> Option<Lowered> {
    use crate::compiler_triggers::{entry_damage, source_combat_pump};
    let trigger = if is_source_entry(event) {
        entry_damage::entry_trigger(None)
    } else if matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    ) {
        source_combat_pump::source_attack_spec()
    } else {
        return None;
    };
    let (targets, recipient) = if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        && unannounced(announcement)
    {
        (Vec::new(), EffectRecipient::Source)
    } else if first_target(objects) {
        (
            vec![crate::ability_spec::one(spell_program::creature_filter(
                single_target(announcement)?,
            )?)],
            EffectRecipient::Target,
        )
    } else {
        return None;
    };
    let effect = super::object_count::pump(power, toughness, recipient)?;
    Some((
        crate::AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "trigger.counted_pump",
        "continuous.counted_pump",
    ))
}

fn entry_target_keyword(target: &ir::TargetSpec, changes: &[ir::Change]) -> Option<Lowered> {
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let predicate = spell_program::creature_filter(target)
        .or_else(|| other_controlled_creature(&target.filter))
        .or_else(|| super::target_move::destruction_filter(&target.filter))?;
    Some((
        targeted_keyword_ast(
            crate::compiler_triggers::entry_damage::entry_trigger(None),
            predicate,
            changes,
        )?,
        "trigger.source_enters_target_characteristics",
        "modify.target_characteristics_entry_keyword_eot",
    ))
}

fn attack_target_keyword(target: &ir::TargetSpec, changes: &[ir::Change]) -> Option<Lowered> {
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    Some((
        targeted_keyword_ast(
            crate::compiler_triggers::source_attack_draw::source_attack_trigger(),
            spell_program::characteristic_conjunction(&target.filter)?,
            changes,
        )?,
        "trigger.source_attacks_target_characteristics",
        "modify.target_characteristics_attack_keyword_eot",
    ))
}

fn targeted_keyword_ast(
    trigger: crate::TriggerSpec,
    predicate: crate::TargetSpecPredicate,
    changes: &[ir::Change],
) -> Option<crate::AbilityAst> {
    use ir::{Change, Expr};

    let (pump, keyword) = match changes {
        [Change::GrantKeyword(keyword)] => (None, keyword),
        [
            Change::Pump {
                power: Expr::Constant(power),
                toughness: Expr::Constant(toughness),
            },
            Change::GrantKeyword(keyword),
        ] => (Some((*power, *toughness)), keyword),
        _ => return None,
    };
    let mut effects = Vec::new();
    if let Some((power, toughness)) = pump {
        effects.push(EffectSpec::Pump {
            power: NumberExpr::Constant(power),
            toughness: NumberExpr::Constant(toughness),
            recipient: EffectRecipient::Target,
        });
    }
    effects.push(EffectSpec::GrantKeyword {
        keyword: super::super::keywords::granted_flag(keyword)?,
        recipient: EffectRecipient::Target,
    });
    Some(crate::AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: vec![crate::ability_spec::one(predicate)],
        mode_choice: None,
        effects,
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}

fn other_controlled_creature(filter: &ir::ObjectFilter) -> Option<crate::TargetSpecPredicate> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    if filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        || !filters.iter().any(|filter| {
            matches!(filter, Filter::Not(excluded)
                if matches!(excluded.as_ref(), Filter::SameObject(ObjectRef::Source)))
        })
    {
        return None;
    }
    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        crate::TargetSpecControllerRelation::SourceController,
    );
    let crate::TargetSpecPredicate::PermanentCharacteristics { exclude_source, .. } =
        &mut predicate
    else {
        return None;
    };
    *exclude_source = true;
    Some(predicate)
}

fn entry_set_pump(
    changes: &[ir::Change],
    controller: EffectRecipient,
    exclude_source: bool,
) -> Option<Lowered> {
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
        riders @ ..,
    ] = changes
    else {
        return None;
    };
    let keyword = match riders {
        [] => None,
        [ir::Change::GrantKeyword(keyword)] => Some(super::super::keywords::granted_flag(keyword)?),
        _ => return None,
    };
    crate::compiler_triggers::enters_pump_set::entry(
        *power,
        *toughness,
        keyword,
        controller,
        exclude_source,
    )
}

fn creature_set_scope(objects: &ir::ObjectSet) -> Option<(EffectRecipient, bool)> {
    use ir::{ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let exclude_source = filters.iter().any(|filter| {
        matches!(filter, ObjectFilter::Not(inner) if matches!(inner.as_ref(), ObjectFilter::SameObject(ObjectRef::Source)))
    });
    let controller = filters.iter().find_map(|filter| match filter {
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)) => {
            Some(EffectRecipient::AbilityController)
        }
        ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)) => {
            Some(EffectRecipient::OpponentsOfAbilityController)
        }
        _ => None,
    })?;
    (filters.len() == 2 + usize::from(exclude_source)
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Creature))))
    .then_some((controller, exclude_source))
}

fn blocks_or_blocked(events: &[ir::EventSpec]) -> bool {
    use ir::{EventSpec::Object, ObjectEvent, ObjectFilter::SameObject, ObjectRef::Source};
    let [
        Object {
            event: first,
            objects: SameObject(Source),
        },
        Object {
            event: second,
            objects: SameObject(Source),
        },
    ] = events
    else {
        return false;
    };
    matches!(
        (first, second),
        (ObjectEvent::Blocks, ObjectEvent::BecomesBlocked)
            | (ObjectEvent::BecomesBlocked, ObjectEvent::Blocks)
    )
}

pub(super) fn other_controlled_creatures(filters: &[ir::ObjectFilter]) -> bool {
    use ir::{ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    matches!(
        filters,
        [
            ObjectFilter::CardType(CardType::Creature),
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            ObjectFilter::Not(excluded),
        ] if matches!(excluded.as_ref(), ObjectFilter::SameObject(ObjectRef::Source))
    )
}
