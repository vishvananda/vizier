//! Lower damage replacements whose event scope and lifetime match engine shields.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{one, spell_effects};
use crate::{
    AbilityAst, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageSourceSpec, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    PreventedDamageKind, TargetSpecPredicate,
};

use super::{
    Lowered, activation, aura, creature_permanent, creature_target, single_announced_target,
    single_operation, single_target, spell_program, target_domain, unannounced,
    unrestricted_activation,
};

#[path = "compiler_oracle_grammar_prevention_choice.rs"]
mod choice;
#[path = "compiler_oracle_grammar_combat_protection.rs"]
mod combat_protection;
#[path = "compiler_oracle_grammar_damage_redirection.rs"]
mod redirection;
#[path = "compiler_oracle_grammar_spell_interception.rs"]
mod spell_interception;
pub(super) fn spell_program_interception(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    spell_interception::lower(announcement, body)
        .or_else(|| combat_protection::spell(announcement, body))
}

struct Shield {
    effect: EffectSpec,
    target: Option<TargetSpecPredicate>,
    spell_presentation: Option<(&'static str, Option<EffectDuration>)>,
    activation_syntax: &'static str,
    mechanic: &'static str,
    duration: Option<EffectDuration>,
}

pub(super) fn spell(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<Lowered> {
    if let Some(lowered) = spell_interception::creature_redirection(announcement, operation) {
        return Some(lowered);
    }
    let shield = shield(announcement, operation, false)?;
    let (syntax, duration) = shield.spell_presentation?;
    Some((
        spell_effects(
            shield.target.map(one).into_iter().collect(),
            vec![shield.effect],
            duration,
        ),
        syntax,
        shield.mechanic,
    ))
}

pub(super) fn creature_shield_mode(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<crate::ModeSpec> {
    let announced = single_announced_target(announcement)?;
    if !creature_permanent(announced) || announced.players.is_some() {
        return None;
    }
    let shield = shield(announcement, single_operation(body)?, false)?;
    let target = shield.target?;
    (target == creature_target() && shield.duration.is_none()).then_some(())?;
    crate::compiler_modal::one_or_both::mode_from_spell(spell_effects(
        vec![one(target)],
        vec![shield.effect],
        None,
    ))
}

pub(super) fn counter_backed_self(
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition,
        Expr::Constant,
        Instruction::{Effect, If},
        ObjectFilter as Filter,
        ObjectRef::Source,
        ObjectSet, Operation,
    };

    if !matches!(
        event,
        ir::ReplacementEvent::Damage(ir::DamageEvent {
            kind: ir::DamageKind::Any,
            source_kind: ir::ObjectKind::Any,
            sources: Filter::Any,
            recipients: ir::DamageRecipients::Objects(Filter::SameObject(Source)),
            subject: ir::DamageSubject::Recipient,
            grouping: ir::DamageGrouping::SourceRecipient,
        })
    ) {
        return None;
    }
    let [
        If {
            condition:
                Condition::ObjectMatches {
                    object: Source,
                    filter:
                        Filter::Counters {
                            kind: Some(kind),
                            comparison: ir::Comparison::Greater,
                            value: Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let [
        Effect {
            operation: Operation::RemoveCounters { removals },
            ..
        },
        Effect {
            operation:
                Operation::ModifyEvent {
                    change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ObjectSet::One(Source)),
            kind: Some(removes),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(Constant(1))),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let kind = super::permanents::counter(kind)?;
    (kind == super::permanents::counter(removes)?)
        .then(|| crate::compiler_source_counters::counter_backed_self_prevention(kind))
}

/// Match a per-source/per-recipient replacement for a controlled odd-MV
/// source. This matcher does not authorize the runtime replacement cursor.
pub(super) fn controlled_odd_source_double_damage(
    event: &ir::DamageEvent,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Comparison, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, Expr, NumberTest,
        ObjectFilter, ObjectKind, PlayerRef, PlayerSet, Property,
    };
    if !matches!(event.kind, DamageKind::Any)
        || !matches!(event.source_kind, ObjectKind::Any)
        || !matches!(event.grouping, DamageGrouping::SourceRecipient)
        || event.subject != DamageSubject::Recipient
        || !matches!(
            &event.recipients,
            DamageRecipients::ObjectsAndPlayers {
                objects: ObjectFilter::Any,
                players: PlayerSet::All,
            }
        )
    {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &event.sources else {
        return None;
    };
    let controller = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    let odd = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::Property {
                property: Property::ManaValue,
                test: NumberTest::Compare {
                    comparison: Comparison::SameParity,
                    value: Expr::Constant(1)
                }
            }
        )
    };
    if filters.len() != 2
        || filters.iter().filter(|filter| controller(filter)).count() != 1
        || filters.iter().filter(|filter| odd(filter)).count() != 1
    {
        return None;
    }
    let ir::Operation::ModifyEvent {
        change: ir::EventChange::SetAmount(Expr::Multiply(left, right)),
    } = single_operation(body)?
    else {
        return None;
    };
    if !matches!(
        (left.as_ref(), right.as_ref()),
        (Expr::Constant(2), Expr::EventAmount) | (Expr::EventAmount, Expr::Constant(2))
    ) {
        return None;
    }
    Some((
        crate::ability_spec::static_effect_ast_with_zones(
            crate::EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::DoubleDamageFromControlledOddManaSources,
            ),
            vec![crate::AbilityZone::Battlefield],
        ),
        "replacement.controlled_odd_mana_source_damage",
        "damage.double_controlled_odd_source",
    ))
}

pub(super) fn static_prevention(event: &ir::DamageEvent, body: &ir::Program) -> Option<Lowered> {
    use super::target_move::type_filter;
    use crate::{
        StaticDamageCardType, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
        StaticDamageSource,
    };
    use ir::{DamageRecipients, ObjectFilter as Filter, ObjectKind, ObjectRef::Source};
    if !matches!(event.kind, ir::DamageKind::Any)
        || !matches!(event.grouping, ir::DamageGrouping::SourceRecipient)
        || event.subject != ir::DamageSubject::Recipient
        || !matches!(
            single_operation(body)?,
            ir::Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
            }
        )
    {
        return None;
    }
    let (source, recipient) = match (&event.source_kind, &event.sources, &event.recipients) {
        (
            ObjectKind::Any,
            Filter::Any,
            DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ) => (StaticDamageSource::Any, StaticDamageRecipient::Controller),
        (ObjectKind::Spell, filter, DamageRecipients::Any) => {
            let types = if let Filter::AnyOf(types) = filter {
                types.as_slice()
            } else {
                std::slice::from_ref(filter)
            };
            if types.is_empty() {
                return None;
            }
            (
                StaticDamageSource::CardTypes(
                    types
                        .iter()
                        .map(|part| match part {
                            Filter::CardType(CardType::Instant) => {
                                Some(StaticDamageCardType::Instant)
                            }
                            Filter::CardType(CardType::Sorcery) => {
                                Some(StaticDamageCardType::Sorcery)
                            }
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?,
                ),
                StaticDamageRecipient::All,
            )
        }
        (ObjectKind::Any, Filter::Any, DamageRecipients::Objects(Filter::AllOf(parts)))
            if parts.len() == 2
                && parts
                    .iter()
                    .any(|part| matches!(part, Filter::CardType(CardType::Creature)))
                && parts.iter().any(|part| {
                    matches!(
                        part,
                        Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                    )
                }) =>
        {
            (
                StaticDamageSource::Any,
                StaticDamageRecipient::ControllerCreatures,
            )
        }
        (ObjectKind::Any, filter, DamageRecipients::Objects(Filter::SameObject(Source))) => {
            (any_damage_source(filter)?, StaticDamageRecipient::Source)
        }
        (ObjectKind::Permanent, filter, DamageRecipients::Objects(Filter::SameObject(Source))) => (
            permanent_damage_source(filter)?,
            StaticDamageRecipient::Source,
        ),
        (ObjectKind::Any, filter, DamageRecipients::Objects(Filter::SameObject(host)))
            if is_host(host) =>
        {
            let types = match filter {
                Filter::AllOf(parts) if !parts.is_empty() => {
                    parts.iter().map(type_filter).collect::<Option<Vec<_>>>()?
                }
                filter => vec![type_filter(filter)?],
            };
            (
                StaticDamageSource::PermanentTypes(types),
                StaticDamageRecipient::AttachedObject,
            )
        }
        _ => return None,
    };
    Some(crate::compiler_static_damage::interception(
        EffectSpec::StaticDamageInterception {
            source,
            recipient,
            condition: StaticDamageCondition::Always,
            outcome: StaticDamageOutcome::Prevent,
        },
    ))
}

#[path = "compiler_oracle_grammar_static_damage_conditions.rs"]
mod static_conditions;
pub(super) use static_conditions::conditional_interception;

fn any_damage_source(filter: &ir::ObjectFilter) -> Option<crate::StaticDamageSource> {
    use super::target_move::{permanent_subtype, type_filter};
    use crate::StaticDamageSource;
    use ir::ObjectFilter as Filter;
    Some(match filter {
        Filter::Subtype(subtype) => StaticDamageSource::Subtype(permanent_subtype(subtype)?),
        Filter::AllOf(parts) if !parts.is_empty() => {
            let mut types = parts.iter().map(type_filter).collect::<Option<Vec<_>>>()?;
            types.sort_by_key(|kind| kind.runtime_bit());
            if types.windows(2).any(|pair| pair[0] == pair[1]) {
                return None;
            }
            StaticDamageSource::PermanentTypes(types)
        }
        filter => StaticDamageSource::PermanentTypes(vec![type_filter(filter)?]),
    })
}

fn permanent_damage_source(filter: &ir::ObjectFilter) -> Option<crate::StaticDamageSource> {
    use super::target_move::{permanent_subtype, type_filter};
    use crate::StaticDamageSource;
    use ir::ObjectFilter as Filter;
    Some(match filter {
        Filter::Subtype(subtype) => {
            StaticDamageSource::BattlefieldSubtype(permanent_subtype(subtype)?)
        }
        Filter::AllOf(parts) if !parts.is_empty() => {
            let mut types = parts.iter().map(type_filter).collect::<Option<Vec<_>>>()?;
            types.sort_by_key(|kind| kind.runtime_bit());
            if types.windows(2).any(|pair| pair[0] == pair[1]) {
                return None;
            }
            StaticDamageSource::BattlefieldTypes(types)
        }
        filter => StaticDamageSource::BattlefieldTypes(vec![type_filter(filter)?]),
    })
}

pub(super) fn untap_prevent_combat(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    combat_untap_shape(body)?;
    Some((
        spell_effects(
            vec![one(spell_program::creature_filter(
                single_announced_target(announcement)?,
            )?)],
            crate::compiler_activated::combat_untap_effects(),
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.ordered_effects",
        "damage.prevention.combat_to_and_by_target",
    ))
}

fn combat_untap_shape(body: &ir::Program) -> Option<()> {
    use ir::{Instruction::Effect, ObjectRef, Operation};
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation: replacement,
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    super::first_target(objects).then_some(())?;
    combat_to_and_by(replacement, |object| {
        matches!(
            object,
            ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
    })
}

pub(super) fn source_blocks(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Blocks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    ) {
        return None;
    }
    combat_to_and_by(single_operation(body)?, |object| {
        matches!(object, ir::ObjectRef::EventSubject)
    })?;
    Some(crate::compiler_blocker_combat_prevention::source_blocks())
}

fn combat_to_and_by(
    operation: &ir::Operation,
    subject: impl Fn(&ir::ObjectRef) -> bool,
) -> Option<()> {
    use ir::{DamageRecipients, ObjectFilter};
    let ir::Operation::CreateReplacement {
        event: ir::ReplacementEvent::Either(events),
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::EndOfTurn,
        body,
    } = operation
    else {
        return None;
    };
    if !matches!(
        single_operation(body)?,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
        }
    ) {
        return None;
    }
    let [
        ir::ReplacementEvent::Damage(first),
        ir::ReplacementEvent::Damage(second),
    ] = events.as_slice()
    else {
        return None;
    };
    let subject_filter = |filter: &ObjectFilter| matches!(filter, ObjectFilter::SameObject(object) if subject(object));
    let dealt_to = |event: &ir::DamageEvent| {
        matches!(&event.recipients, DamageRecipients::Objects(filter) if subject_filter(filter))
            && matches!(event.sources, ObjectFilter::Any)
            && matches!(event.source_kind, ir::ObjectKind::Any)
    };
    let dealt_by = |event: &ir::DamageEvent| {
        matches!(event.recipients, DamageRecipients::Any)
            && subject_filter(&event.sources)
            && matches!(event.source_kind, ir::ObjectKind::Permanent)
    };
    if [first, second].iter().any(|event| {
        !matches!(event.kind, ir::DamageKind::Combat)
            || !matches!(event.grouping, ir::DamageGrouping::SourceRecipient)
            || !matches!(event.subject, ir::DamageSubject::Recipient)
    }) || !((dealt_to(first) && dealt_by(second)) || (dealt_by(first) && dealt_to(second)))
    {
        return None;
    }
    Some(())
}

fn attacking_untap(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    printed_clause: Option<&str>,
) -> Option<Lowered> {
    use crate::TargetSpecControllerRelation as Relation;
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One};
    let target = single_announced_target(announcement)?;
    if target.players.is_some()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !filters
        .iter()
        .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::Attacking))
    {
        return None;
    }
    let controller = match filters.len() {
        2 => Relation::Any,
        3 if filters
            .iter()
            .any(|filter| matches!(filter, Filter::ControlledBy(One(AbilityController)))) =>
        {
            Relation::SourceController
        }
        _ => return None,
    };
    let activation = activation::fixed_activation(cost, limits)?;
    if !activation.taps_source || activation.source_disposition.leaves_battlefield() {
        return None;
    }
    combat_untap_shape(body)?;
    let uses_pronoun = printed_clause
        .is_some_and(|clause| clause.ends_with("dealt to and dealt by it this turn."));
    Some(crate::compiler_activated::untap_and_prevent_combat_damage(
        activation,
        controller,
        uses_pronoun,
    ))
}

pub(super) fn next_damage_to_any_target(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<EffectSpec> {
    let shield = shield(announcement, operation, false)?;
    if shield.target != Some(TargetSpecPredicate::Any) || shield.duration.is_some() {
        return None;
    }
    matches!(
        &shield.effect,
        EffectSpec::Primitive(EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::Next(NumberExpr::Constant(_)),
            subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
            source: DamageSourceSpec::Any,
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
        })
    )
    .then_some(shield.effect)
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    printed_clause: Option<&str>,
    aura_host: Option<aura::Host>,
) -> Option<Lowered> {
    let creature_host = aura_host.is_some_and(aura::Host::creature);
    let Some(operation) = single_operation(body) else {
        return attacking_untap(cost, limits, announcement, body, printed_clause).or_else(|| {
            unrestricted_activation(limits)
                .then(|| choice::activated(cost, limits, announcement, body, creature_host))
                .flatten()
        });
    };
    let shield = shield(announcement, operation, creature_host)
        .or_else(|| redirection::shield(announcement, operation, creature_host))?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    // These clauses have the same shield. The catalog distinguishes their
    // printed subject when a counter pays for it.
    let mechanic = if activation.source_counter_cost.is_some()
        && shield.mechanic == "damage.prevention.source"
        && printed_clause.is_some_and(|clause| clause.ends_with("to this creature this turn."))
    {
        "damage.prevention.source_explicit"
    } else {
        shield.mechanic
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: shield.target.map(one).into_iter().collect(),
            mode_choice: None,
            effects: vec![shield.effect],
            duration: shield.duration,
        },
        shield.activation_syntax,
        mechanic,
    ))
}

fn damage_replacement(
    operation: &ir::Operation,
) -> Option<(&ir::DamageEvent, &ir::ReplacementLimit, &ir::EventChange)> {
    let (event, limit, body) = damage_replacement_body(operation)?;
    let ir::Operation::ModifyEvent { change } = single_operation(body)? else {
        return None;
    };
    Some((event, limit, change))
}

fn damage_replacement_body(
    operation: &ir::Operation,
) -> Option<(&ir::DamageEvent, &ir::ReplacementLimit, &ir::Program)> {
    let ir::Operation::CreateReplacement {
        event: ir::ReplacementEvent::Damage(event),
        limit,
        duration: ir::Duration::EndOfTurn,
        body,
    } = operation
    else {
        return None;
    };
    (matches!(event.grouping, ir::DamageGrouping::SourceRecipient)
        && event.subject == ir::DamageSubject::Recipient)
        .then_some((event, limit, body))
}

fn shield(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    creature_host: bool,
) -> Option<Shield> {
    use ir::{DamageKind, DamageRecipients, ObjectFilter, ObjectKind, ObjectRef, ReplacementLimit};

    let (event, limit, ir::EventChange::PreventDamage(ir::DamagePrevention::All)) =
        damage_replacement(operation)?
    else {
        return None;
    };
    match (
        limit,
        &event.kind,
        &event.recipients,
        &event.source_kind,
        &event.sources,
    ) {
        (
            ReplacementLimit::UntilExpired,
            DamageKind::Combat,
            DamageRecipients::Any,
            ObjectKind::Any,
            ObjectFilter::Any,
        ) if unannounced(announcement) => Some(Shield {
            effect: prevent(
                DamagePreventionAmount::All,
                DamagePreventionSubject::All,
                DamageSourceSpec::Any,
                PreventedDamageKind::Combat,
            ),
            target: None,
            spell_presentation: Some(("spell.prevent_all_combat_damage", None)),
            activation_syntax: "activated.prevent_all_combat_damage",
            mechanic: "damage.prevention.combat",
            duration: Some(EffectDuration::UntilEndOfTurn),
        }),
        (
            ReplacementLimit::UntilExpired,
            DamageKind::Combat,
            DamageRecipients::Any,
            ObjectKind::Permanent,
            ObjectFilter::SameObject(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
        ) => {
            let target = single_announced_target(announcement)?;
            if target.players.is_some() {
                return None;
            }
            Some(Shield {
                effect: prevent(
                    DamagePreventionAmount::All,
                    DamagePreventionSubject::All,
                    DamageSourceSpec::Target,
                    PreventedDamageKind::Combat,
                ),
                target: Some(spell_program::creature_filter(target)?),
                spell_presentation: Some((
                    "spell.targeted_combat_source_prevention",
                    Some(EffectDuration::UntilEndOfTurn),
                )),
                activation_syntax: "activated.targeted_combat_source_prevention",
                mechanic: "damage.prevention.combat_by_target",
                duration: Some(EffectDuration::UntilEndOfTurn),
            })
        }
        (
            ReplacementLimit::TotalDamage(ir::Expr::Constant(amount)),
            DamageKind::Any,
            recipients,
            ObjectKind::Any,
            ObjectFilter::Any,
        ) if u32::try_from(*amount).ok()? > 0 => {
            fixed_shield(announcement, recipients, *amount, creature_host)
        }
        _ => source_filtered_shield(announcement, event, limit),
    }
}

fn fixed_shield(
    announcement: &ir::Announcement,
    recipients: &ir::DamageRecipients,
    amount: i64,
    creature_host: bool,
) -> Option<Shield> {
    use ir::{DamageRecipients, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};

    let (recipient, target, spell_syntax, activation_syntax, mechanic) = match recipients {
        DamageRecipients::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        } => {
            let target = single_announced_target(announcement)?;
            let (target, spell_syntax) = if matches!(target.kind, ir::TargetKind::DamageRecipient)
                && matches!(target.filter, ObjectFilter::Any)
                && target.players.is_none()
            {
                (TargetSpecPredicate::Any, Some("spell.targeted_prevention"))
            } else {
                return None;
            };
            (
                EffectRecipient::Target,
                Some(target),
                spell_syntax,
                "activated.targeted_prevention",
                "damage.prevention.target",
            )
        }
        DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        })) => (
            EffectRecipient::Target,
            Some(fixed_creature_target(single_target(announcement)?)?),
            None,
            "activated.targeted_prevention",
            "damage.prevention.target",
        ),
        DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController))
            if unannounced(announcement) =>
        {
            (
                EffectRecipient::AbilityController,
                None,
                None,
                "activated.controller_prevention",
                "damage.prevention.controller",
            )
        }
        DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Source))
            if unannounced(announcement) =>
        {
            (
                EffectRecipient::Source,
                None,
                None,
                "activated.source_prevention",
                "damage.prevention.source",
            )
        }
        DamageRecipients::Objects(ObjectFilter::SameObject(attached))
            if creature_host
                && unannounced(announcement)
                && super::attached_effects::resolution_host(attached) =>
        {
            (
                EffectRecipient::AttachedObject,
                None,
                None,
                "activated.controller_prevention",
                "damage.prevention.controller",
            )
        }
        _ => return None,
    };
    Some(Shield {
        effect: prevent(
            DamagePreventionAmount::Next(NumberExpr::Constant(amount)),
            DamagePreventionSubject::Recipient(recipient),
            DamageSourceSpec::Any,
            PreventedDamageKind::Any,
        ),
        target,
        spell_presentation: spell_syntax.map(|syntax| (syntax, None)),
        activation_syntax,
        mechanic,
        duration: None,
    })
}

fn fixed_creature_target(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::CardType as Type;
    if creature_permanent(target) {
        return Some(creature_target());
    }
    (target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && has_creature_filter(&target.filter, |filter| {
        matches!(filter, Type(CardType::Artifact))
    }))
    .then(crate::compiler_clause_parts::artifact_creature_target)
}

fn is_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn has_creature_filter(
    filter: &ir::ObjectFilter,
    qualifier: impl Fn(&ir::ObjectFilter) -> bool,
) -> bool {
    use ir::ObjectFilter::{AllOf, CardType as Type};
    matches!(filter, AllOf(filters) if matches!(
        filters.as_slice(),
        [Type(CardType::Creature), other] | [other, Type(CardType::Creature)] if qualifier(other)
    ))
}

fn controller_damage(event: &ir::DamageEvent) -> bool {
    matches!(
        event.recipients,
        ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    )
}

fn source_filtered_shield(
    announcement: &ir::Announcement,
    event: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
) -> Option<Shield> {
    use ir::{ObjectFilter as Filter, ObjectRef, ReplacementLimit as Limit};
    if !unannounced(announcement)
        || !controller_damage(event)
        || !matches!(event.source_kind, ir::ObjectKind::Permanent)
        || !matches!(event.kind, ir::DamageKind::Any)
    {
        return None;
    }
    let flying = |filter: &Filter| matches!(filter, Filter::HasKeyword(ir::Keyword::Flying));
    let (source, activation_syntax, mechanic) = match (limit, &event.sources) {
        (Limit::NextOccurrence, Filter::SameObject(ObjectRef::Source)) => (
            DamageSourceSpec::Source,
            "activated.source_damage_prevention",
            "damage.prevention.source_damage",
        ),
        (Limit::UntilExpired, filter) if has_creature_filter(filter, flying) => (
            DamageSourceSpec::FlyingCreatures,
            "activated.controller_prevention_flying_creatures",
            "damage.prevention.flying_creatures",
        ),
        (Limit::UntilExpired, Filter::AllOf(filters))
            if filters.len() == 3
                && filters
                    .iter()
                    .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
                && filters
                    .iter()
                    .any(|filter| matches!(filter, Filter::Attacking))
                && filters
                    .iter()
                    .any(|filter| matches!(filter, Filter::Not(filter) if flying(filter))) =>
        {
            (
                DamageSourceSpec::AttackingCreaturesWithoutFlying,
                "activated.controller_prevention_attacking_creatures_without_flying",
                "damage.prevention.attacking_creatures_without_flying",
            )
        }
        _ => return None,
    };
    Some(Shield {
        effect: prevent(
            DamagePreventionAmount::All,
            DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
            source,
            PreventedDamageKind::Any,
        ),
        target: None,
        spell_presentation: None,
        activation_syntax,
        mechanic,
        duration: None,
    })
}

fn prevent(
    amount: DamagePreventionAmount,
    subject: DamagePreventionSubject,
    source: DamageSourceSpec,
    kind: PreventedDamageKind,
) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::PreventDamage {
        amount,
        subject,
        source,
        kind,
        rider: DamagePreventionRider::None,
    })
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod controlled_odd_double_tests {
    const SOURCE: &str = r#"{"oracle_id":"6985c8a9-9299-461b-8bef-bd2b2c739c11","name":"Obosh, the Preypiercer","layout":"normal","mana_cost":"{3}{B/R}{B/R}","type_line":"Legendary Creature — Hellion Horror","oracle_text":"Companion — Your starting deck contains only cards with odd mana values and land cards. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nIf a source you control with an odd mana value would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.","power":"3","toughness":"5","keywords":["Companion","Double"]}"#;

    #[test]
    fn exact_printing_has_typed_odd_source_replacement_and_renderer() {
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(SOURCE, &rules).expect("complete pinned Obosh");
        let falsely_claimed_double = SOURCE.replace("\\nIf a source you control with an odd mana value would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.", "");
        assert!(
            crate::compile_json_line(&falsely_claimed_double, &rules).is_err(),
            "Double metadata alone cannot invent a doubling effect"
        );
        assert!(card.abilities.iter().any(|ability| matches!(
            vizier_content_magic::decode_static_restriction(&ability.program),
            Ok(vizier_content_magic::StaticRestriction::DoubleDamageFromControlledOddManaSources)
        )));
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let artifact = crate::compile_cardpack_artifact(SOURCE, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert!(report.plain_text(&pack.catalog).unwrap().contains(
            "If a source you control with an odd mana value would deal damage to a permanent or player, it deals double that damage to that permanent or player instead."));
        let even = SOURCE.replace("odd mana value would deal", "even mana value would deal");
        assert!(
            crate::compile_json_line(&even, &rules).is_err(),
            "do not silently admit even parity"
        );
        let enemy = SOURCE.replace(
            "a source you control with an odd",
            "a source an opponent controls with an odd",
        );
        assert!(
            crate::compile_json_line(&enemy, &rules).is_err(),
            "do not admit the other controller"
        );
    }
}
