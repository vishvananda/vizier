//! Battlefield entry selectors and their unions with source entry or Room unlock.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    AbilityAst, CounterChangeAmount, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, PermanentType, SpellEffectSpec, TargetSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::{
    Lowered, Source, counters, damage, is_source_entry, single_announced_target, single_operation,
    tokens, unannounced,
};

enum Entry {
    Subtype(&'static str),
    ControlledSubtype(&'static str),
    Enchantment(TriggerSubject),
    EnchantmentOrRoom,
    OtherCreature,
    Land,
}

pub(super) fn lower(ability: &ir::Ability, source: Source<'_>) -> Option<Lowered> {
    let mut label = None;
    let mut reminder = false;
    let mut ability = ability;
    while let ir::Ability::WithPresentation {
        ability: inner,
        label: word,
        reminder: printed,
    } = ability
    {
        label = label.or(word.as_deref());
        reminder |= printed;
        ability = inner;
    }
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let entry = entry(event)?;
    if matches!(entry, Entry::Land) {
        return land_life(announcement, body)
            .or_else(|| land_pump(announcement, body, label))
            .or_else(|| land_double_source_counters(announcement, body, label));
    }
    let (filter, subject, additional, syntax, capability) = match entry {
        Entry::Subtype(subtype) => (
            TargetSpecPredicate::PermanentSubtype(subtype.to_owned()),
            TriggerSubject::SourceOrMatching,
            Vec::new(),
            subtype_syntax(source),
            if label == Some("Rally") {
                "trigger.subtype_entry_ability_word"
            } else {
                "trigger.source_or_subtype_entry"
            },
        ),
        Entry::ControlledSubtype(subtype) => (
            TargetSpecPredicate::PermanentSubtype(subtype.to_owned()),
            TriggerSubject::Any,
            Vec::new(),
            "trigger.controlled_subtype_entry_return_source",
            "trigger.controlled_subtype_entry_return_source",
        ),
        Entry::Enchantment(subject) => (
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Enchantment]),
            subject,
            Vec::new(),
            "trigger.enchantment_entry",
            if label == Some("Constellation") {
                "trigger.constellation"
            } else {
                "trigger.enchantment_entry"
            },
        ),
        Entry::EnchantmentOrRoom => (
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Enchantment]),
            TriggerSubject::Any,
            vec![TriggerEventKind::RoomFullyUnlocked],
            "trigger.enchantment_entry_or_full_room_unlock",
            if label == Some("Eerie") {
                "trigger.eerie"
            } else {
                "trigger.enchantment_entry_or_full_room_unlock"
            },
        ),
        Entry::OtherCreature => (
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            TriggerSubject::Any,
            Vec::new(),
            creature_entry_syntax(body, source),
            if label == Some("Alliance") {
                "trigger.alliance"
            } else {
                "trigger.other_controlled_creature_entry"
            },
        ),
        Entry::Land => return None,
    };
    let (targets, effects, duration) = instructions(&entry, announcement, body, reminder, source)?;
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, Some(filter), effects);
    let AbilityAst::TriggeredEffects {
        trigger,
        targets: slots,
        duration: span,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.subject = subject;
    trigger.exclude_source = matches!(entry, Entry::OtherCreature);
    trigger.additional_events = additional;
    *slots = targets;
    *span = duration;
    Some((ast, syntax, capability))
}

fn entry(event: &ir::EventSpec) -> Option<Entry> {
    use ir::{EventSpec, ObjectFilter, PlayerEvent, PlayerRef, PlayerSet};

    let EventSpec::AnyOf(events) = event else {
        if let Some(filter) = entry_filter(event, false) {
            return match filter {
                ObjectFilter::CardType(CardType::Enchantment) => {
                    Some(Entry::Enchantment(TriggerSubject::Any))
                }
                ObjectFilter::CardType(CardType::Land) => Some(Entry::Land),
                ObjectFilter::Subtype(subtype) => Some(Entry::ControlledSubtype(
                    super::target_move::permanent_subtype_label(subtype)?,
                )),
                _ => None,
            };
        }
        return matches!(
            entry_filter(event, true)?,
            ObjectFilter::CardType(CardType::Creature)
        )
        .then_some(Entry::OtherCreature);
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    let is_room_unlock = |event: &EventSpec| {
        matches!(
            event,
            EventSpec::Player {
                event: PlayerEvent::FullyUnlocksRoom,
                players: PlayerSet::One(PlayerRef::AbilityController),
                objects: Some(ObjectFilter::Subtype(SubType::Room)),
            }
        )
    };
    let (matching, other) = if is_source_entry(first) || is_room_unlock(first) {
        (second, first)
    } else {
        (first, second)
    };
    if is_source_entry(other) {
        match entry_filter(matching, true)? {
            ObjectFilter::Subtype(subtype) => {
                Some(Entry::Subtype(tokens::creature_subtype(subtype)?))
            }
            filter if enchantment(filter) => {
                Some(Entry::Enchantment(TriggerSubject::SourceOrMatching))
            }
            _ => None,
        }
    } else if is_room_unlock(other) {
        enchantment(entry_filter(matching, false)?).then_some(Entry::EnchantmentOrRoom)
    } else {
        None
    }
}

fn enchantment(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::CardType(CardType::Enchantment))
}

pub(super) fn entry_filter(
    event: &ir::EventSpec,
    excludes_source: bool,
) -> Option<&ir::ObjectFilter> {
    let (excludes, mut qualifiers) = controlled_entry_qualifiers(event)?;
    let qualifier = qualifiers.next()?;
    (excludes == excludes_source
        && qualifiers.next().is_none()
        && matches!(
            qualifier,
            ir::ObjectFilter::CardType(_) | ir::ObjectFilter::Subtype(_)
        ))
    .then_some(qualifier)
}

pub(super) fn controlled_entry_qualifiers(
    event: &ir::EventSpec,
) -> Option<(bool, impl Iterator<Item = &ir::ObjectFilter>)> {
    use ir::{ObjectFilter, ObjectRef, PlayerRef, PlayerSet};

    let ir::EventSpec::Player {
        event: ir::PlayerEvent::EntersUnderControl,
        players: PlayerSet::All,
        objects: Some(ObjectFilter::AllOf(filters)),
    } = event
    else {
        return None;
    };
    let controller = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    let is_another = |filter: &ObjectFilter| matches!(filter, ObjectFilter::Not(inner) if matches!(inner.as_ref(), ObjectFilter::SameObject(ObjectRef::Source)));
    let source_exclusions = filters.iter().filter(|filter| is_another(filter)).count();
    if source_exclusions > 1 || filters.iter().filter(|filter| controller(filter)).count() != 1 {
        return None;
    }
    Some((
        source_exclusions == 1,
        filters
            .iter()
            .filter(move |filter| !controller(filter) && !is_another(filter)),
    ))
}

// The card reference's printed form is presentation metadata.
fn subtype_syntax(source: Source<'_>) -> &'static str {
    use crate::compiler_clause_parts::ClauseCursor;

    let mut cursor = ClauseCursor::new(source.body_for("Rally").unwrap_or_default());
    if !source.name.is_empty() && cursor.take("Whenever ") {
        let mut full = cursor;
        if full.take(source.name) && full.take(" or ") {
            return "trigger.source_or_subtype_entry_named";
        }
        if let Some((short, _)) = source.name.split_once(", ")
            && cursor.take(short)
            && cursor.take(" or ")
        {
            return "trigger.source_or_subtype_entry_short_named";
        }
    }
    "trigger.source_or_subtype_entry"
}

fn creature_entry_syntax(body: &ir::Program, source: Source<'_>) -> &'static str {
    if matches!(
        single_operation(body),
        Some(ir::Operation::DealDamage { .. })
    ) && let Some((_, effect)) = source.clause.and_then(|text| text.split_once(", "))
        && !source.name.is_empty()
    {
        let names = [
            (source.name, "trigger.other_controlled_creature_entry_named"),
            (
                source.name.split(", ").next().unwrap_or(source.name),
                "trigger.other_controlled_creature_entry_short_named",
            ),
        ];
        for (name, syntax) in names {
            if effect
                .split_once(" deals ")
                .is_some_and(|(subject, _)| subject == name)
            {
                return syntax;
            }
        }
    }
    "trigger.other_controlled_creature_entry"
}

fn land_life(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use crate::{TriggerEffect, TriggerPlayer};
    use ir::{Instruction, PlayerRef::AbilityController, PlayerSet};

    unannounced(announcement).then_some(())?;
    let (body, optional) = match body.instructions.as_slice() {
        [
            Instruction::Optional {
                decider: AbilityController,
                body,
            },
        ] => (body, true),
        _ => (body, false),
    };
    let ir::Operation::GainLife {
        players: PlayerSet::One(AbilityController),
        amount: ir::Expr::Constant(amount),
    } = single_operation(body)?
    else {
        return None;
    };
    (*amount > 0).then_some(())?;
    let player = TriggerPlayer::AbilityController;
    let effect = if optional {
        TriggerEffect::MayGainLife {
            player,
            amount: *amount,
        }
    } else {
        TriggerEffect::GainLife {
            player,
            amount: *amount,
        }
    };
    Some((
        land_entry_trigger(vec![EffectSpec::TriggerPlayerChange { effect }], None)?,
        "trigger.landfall_land_enters_gain_life",
        "trigger.landfall_land_entry_life",
    ))
}

fn land_pump(
    announcement: &ir::Announcement,
    body: &ir::Program,
    label: Option<&str>,
) -> Option<Lowered> {
    unannounced(announcement).then_some(())?;
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(body)?
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let mechanic = match label {
        Some("Landfall") => "trigger.landfall_source_pump",
        None => "trigger.land_entry_source_pump",
        Some(_) => return None,
    };
    let ast = land_entry_trigger(
        vec![EffectSpec::Pump {
            power: NumberExpr::Constant(*power),
            toughness: NumberExpr::Constant(*toughness),
            recipient: EffectRecipient::Source,
        }],
        Some(EffectDuration::UntilEndOfTurn),
    )?;
    Some((ast, mechanic, mechanic))
}

fn land_double_source_counters(
    announcement: &ir::Announcement,
    body: &ir::Program,
    label: Option<&str>,
) -> Option<Lowered> {
    unannounced(announcement).then_some(())?;
    let effect = super::counter_doubling::source_effect(single_operation(body)?)?;
    let mechanic = match label {
        Some("Landfall") => "trigger.landfall_double_source_counters",
        None => "trigger.land_entry_double_source_counters",
        Some(_) => return None,
    };
    Some((land_entry_trigger(vec![effect], None)?, mechanic, mechanic))
}

fn land_entry_trigger(
    effects: Vec<EffectSpec>,
    duration: Option<EffectDuration>,
) -> Option<AbilityAst> {
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
        None,
        Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Land,
        ])),
        effects,
    );
    let AbilityAst::TriggeredEffects {
        trigger,
        duration: span,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.subject = TriggerSubject::Any;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    *span = duration;
    Some(ast)
}

type Instructions = (Vec<TargetSpec>, Vec<EffectSpec>, Option<EffectDuration>);

fn instructions(
    entry: &Entry,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Instructions> {
    use ir::{Expr::Constant, Instruction, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};

    if unannounced(announcement) {
        if let [
            Instruction::Optional {
                decider: PlayerRef::AbilityController,
                body,
            },
        ] = body.instructions.as_slice()
            && matches!(entry, Entry::Subtype(_) | Entry::OtherCreature)
        {
            let (ObjectSet::One(ObjectRef::Source), counter, amount) =
                counters::placement(single_operation(body)?)?
            else {
                return None;
            };
            return Some((
                Vec::new(),
                vec![source_counter(counter, amount, true)],
                None,
            ));
        }
        if let [
            Instruction::Effect {
                operation:
                    Operation::LoseLife {
                        amount: Constant(loss),
                        players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                    },
                ..
            },
            Instruction::Effect {
                operation:
                    Operation::GainLife {
                        amount: Constant(gain),
                        players: PlayerSet::One(PlayerRef::AbilityController),
                    },
                ..
            },
        ] = body.instructions.as_slice()
            && matches!(entry, Entry::Subtype(_))
        {
            return Some((
                Vec::new(),
                vec![
                    opponent_loss(*loss)?,
                    EffectSpec::Primitive(EffectPrimitive::LifeGain {
                        amount: NumberExpr::Constant(i64::from(
                            super::spell_program::bounded_count(*gain)?,
                        )),
                        recipient: EffectRecipient::AbilityController,
                    }),
                ],
                None,
            ));
        }
    }
    let operation = single_operation(body)?;
    match (entry, operation) {
        (
            Entry::ControlledSubtype(_),
            Operation::Move {
                objects: ObjectSet::One(ObjectRef::Source),
                destination: ir::MovementDestination::OwnersHand(arrival),
                qualifiers,
            },
        ) if unannounced(announcement)
            && qualifiers.is_empty()
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            Some((
                Vec::new(),
                vec![
                    crate::compiler_activated::source_return::move_source_effect(
                        crate::ZoneMoveDestination::OwnerHand,
                    ),
                ],
                None,
            ))
        }
        (Entry::Subtype(_) | Entry::OtherCreature, Operation::PutCounters { .. })
            if unannounced(announcement) =>
        {
            let (ObjectSet::One(ObjectRef::Source), counter, amount) =
                counters::placement(operation)?
            else {
                return None;
            };
            Some((
                Vec::new(),
                vec![source_counter(counter, amount, false)],
                None,
            ))
        }
        (Entry::OtherCreature, Operation::DealDamage { .. }) => {
            let (recipients, Constant(amount)) = damage::from_source(operation)? else {
                return None;
            };
            (*amount > 0).then_some(())?;
            let amount = *amount;
            let (targets, effect) = if unannounced(announcement) {
                let effect = match recipients {
                    ir::Recipients::Players(PlayerSet::OpponentsOf(
                        PlayerRef::AbilityController,
                    )) => EffectSpec::OpponentDamage {
                        amount: NumberExpr::Constant(amount),
                    },
                    ir::Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)) => {
                        EffectSpec::TriggerPlayerChange {
                            effect: crate::TriggerEffect::DealDamage {
                                player: crate::TriggerPlayer::AbilityController,
                                amount,
                            },
                        }
                    }
                    _ => return None,
                };
                (Vec::new(), effect)
            } else {
                let predicate = damage::target(single_announced_target(announcement)?, recipients)?;
                (
                    vec![crate::ability_spec::one(predicate)],
                    EffectSpec::Primitive(EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(amount),
                        recipient: EffectRecipient::Target,
                    }),
                )
            };
            Some((targets, vec![effect], None))
        }
        (
            Entry::EnchantmentOrRoom,
            Operation::LoseLife {
                amount: Constant(loss),
                players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            },
        ) if unannounced(announcement) => Some((Vec::new(), vec![opponent_loss(*loss)?], None)),
        (
            Entry::EnchantmentOrRoom | Entry::OtherCreature,
            Operation::CreateContinuousEffect {
                source: ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                changes,
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::Snapshot,
            },
        ) if unannounced(announcement) => {
            let [
                ir::Change::Pump {
                    power: Constant(power),
                    toughness: Constant(toughness),
                },
            ] = changes.as_slice()
            else {
                return None;
            };
            Some((
                Vec::new(),
                vec![EffectSpec::Pump {
                    power: NumberExpr::Constant(*power),
                    toughness: NumberExpr::Constant(*toughness),
                    recipient: EffectRecipient::Source,
                }],
                Some(EffectDuration::UntilEndOfTurn),
            ))
        }
        (
            Entry::Subtype(_),
            Operation::CreateContinuousEffect {
                affected: ir::EffectSubjects::Objects(ObjectSet::Zone { filter, .. }),
                changes,
                ..
            },
        ) if super::activation::controlled_creatures(filter)
            && matches!(changes.as_slice(), [ir::Change::Pump { .. }]) =>
        {
            spell_instructions(announcement, operation, reminder, source)
        }
        (_, Operation::SetTapped { tapped: true, .. })
        | (
            Entry::Enchantment(_) | Entry::EnchantmentOrRoom,
            Operation::Draw { .. } | Operation::GainLife { .. } | Operation::Mill { .. },
        )
        | (Entry::EnchantmentOrRoom, Operation::Surveil { .. } | Operation::PutCounters { .. }) => {
            spell_instructions(announcement, operation, reminder, source)
        }
        (Entry::OtherCreature, Operation::Draw { .. } | Operation::GainLife { .. })
            if unannounced(announcement) =>
        {
            spell_instructions(announcement, operation, reminder, source)
        }
        _ => None,
    }
}

fn spell_instructions(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    reminder: bool,
    source: Source<'_>,
) -> Option<Instructions> {
    let (AbilityAst::SpellEffects(spell), ..) =
        super::spell(announcement, operation, reminder, source)?
    else {
        return None;
    };
    let SpellEffectSpec {
        additional_costs,
        targets,
        target_count_cost_increase: None,
        mode_choice: None,
        effects,
        duration,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    } = spell
    else {
        return None;
    };
    additional_costs
        .is_empty()
        .then_some((targets, effects, duration))
}

fn source_counter(counter: crate::CounterKind, amount: i64, optional: bool) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
        optional,
        counter: Some(counter),
        amount: CounterChangeAmount::Fixed(amount),
        recipient: EffectRecipient::Source,
    })
}

fn opponent_loss(loss: i64) -> Option<EffectSpec> {
    Some(EffectSpec::LoseLife {
        amount: NumberExpr::Constant(i64::from(super::spell_program::bounded_count(loss)?)),
        recipient: EffectRecipient::OpponentsOfAbilityController,
    })
}

/// Combine a controlled entry selector with an independently lowered draw action.
pub(super) fn controlled_draw_entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    let (exclude_source, mut qualifiers) = controlled_entry_qualifiers(event)?;
    let first = qualifiers.next()?;
    let filter = match (first, qualifiers.next(), qualifiers.next()) {
        (kind, None, None) => match kind {
            ir::ObjectFilter::CardType(kind) => {
                TargetSpecPredicate::PermanentTypes(vec![super::target_move::permanent_type(kind)?])
            }
            ir::ObjectFilter::Subtype(kind) => {
                TargetSpecPredicate::PermanentSubtype(super::target_move::permanent_subtype(kind)?)
            }
            _ => return None,
        },
        (kind @ ir::ObjectFilter::CardType(_), Some(property), None)
        | (property, Some(kind @ ir::ObjectFilter::CardType(_)), None) => {
            super::fixed_target_exile::numeric(
                vec![super::target_move::type_filter(kind)?],
                property,
            )?
        }
        _ => return None,
    };
    let effect = super::draw_triggers::mandatory_controller_draw(operation)?;
    let mut ast =
        crate::compiler_triggers::source_entry_trigger_ast(None, Some(filter), vec![effect]);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.subject = TriggerSubject::Any;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.exclude_source = exclude_source;
    let syntax = if source
        .clause
        .is_some_and(|text| text.starts_with("Whenever one or more "))
    {
        "trigger.draw_on_controlled_entry_group"
    } else {
        "trigger.draw_on_controlled_entry"
    };
    Some((ast, syntax, syntax))
}
