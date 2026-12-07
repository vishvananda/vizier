//! Bind targeted damage to its announced slot and original source.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{ObjectCountConsumer, one, spell_effects};
use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, NumberVariable, PermanentType, TargetSpecPredicate,
};

use super::{
    Lowered, first_target, is_source_entry, single_announced_target, spell_program, target_domain,
    unannounced, zone_triggers::is_source_death,
};

pub(super) fn target(
    target: &ir::TargetSpec,
    recipients: &ir::Recipients,
) -> Option<TargetSpecPredicate> {
    use TargetSpecPredicate::{
        Any, AttackingOrBlockingCreature, CreatureOrPlaneswalker, OpponentPlayer,
        OpponentPlayerOrPlaneswalker, Player, PlayerOrPlaneswalker,
    };
    use ir::{ObjectFilter, PlayerRef, PlayerSet, Recipients, TargetKind};

    match (&target.kind, &target.filter, &target.players, recipients) {
        (
            TargetKind::DamageRecipient,
            ObjectFilter::Any,
            None,
            Recipients::Targets(ir::TargetSlot(0)),
        ) => Some(Any),
        (
            TargetKind::DamageRecipient,
            ObjectFilter::CardType(CardType::Planeswalker),
            Some(players),
            Recipients::Targets(ir::TargetSlot(0)),
        ) => player_predicate(players, PlayerOrPlaneswalker, OpponentPlayerOrPlaneswalker),
        (
            TargetKind::Player,
            ObjectFilter::Any,
            Some(players),
            Recipients::Players(PlayerSet::One(PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            })),
        ) => player_predicate(players, Player, OpponentPlayer),
        (_, filter, None, Recipients::Objects(objects))
            if first_target(objects)
                && target_domain(
                    target,
                    &ir::ObjectKind::Permanent,
                    ir::EventZone::Battlefield,
                ) =>
        {
            match filter {
                ObjectFilter::AnyOf(filters)
                    if matches!(
                        filters.as_slice(),
                        [
                            ObjectFilter::CardType(CardType::Creature),
                            ObjectFilter::CardType(CardType::Planeswalker)
                        ] | [
                            ObjectFilter::CardType(CardType::Planeswalker),
                            ObjectFilter::CardType(CardType::Creature)
                        ]
                    ) =>
                {
                    Some(CreatureOrPlaneswalker)
                }
                ObjectFilter::AllOf(filters) if attacking_or_blocking(filters) => {
                    Some(AttackingOrBlockingCreature)
                }
                _ => spell_program::creature_filter(target),
            }
        }
        _ => None,
    }
}

fn player_predicate(
    players: &ir::PlayerSet,
    all: TargetSpecPredicate,
    opponents: TargetSpecPredicate,
) -> Option<TargetSpecPredicate> {
    match players {
        ir::PlayerSet::All => Some(all),
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) => Some(opponents),
        _ => None,
    }
}

fn attacking_or_blocking(filters: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter::{AnyOf, Attacking, Blocking, CardType as Type};
    match filters {
        [Type(CardType::Creature), AnyOf(states)] | [AnyOf(states), Type(CardType::Creature)] => {
            matches!(
                states.as_slice(),
                [Attacking, Blocking] | [Blocking, Attacking]
            )
        }
        _ => false,
    }
}

pub(super) fn spell(target_spec: &ir::TargetSpec, operation: &ir::Operation) -> Option<Lowered> {
    let (recipients, amount) = from_source(operation)?;
    let target = target(target_spec, recipients)?;
    match amount {
        ir::Expr::Constant(amount) if *amount > 0 => Some(
            crate::compiler::numeric_effect::targeted_damage(*amount, target, None),
        ),
        ir::Expr::AnnouncedX if target == TargetSpecPredicate::Any => Some(
            crate::compiler::numeric_effect::chosen_x::chosen_x_damage(false),
        ),
        _ => Some((
            spell_effects(vec![one(target)], vec![counted_damage(amount)?], None),
            "spell.targeted_damage",
            "damage.targeted_numeric",
        )),
    }
}

fn counted_damage(amount: &ir::Expr) -> Option<EffectSpec> {
    super::object_count::count_effect(amount, ObjectCountConsumer::DamageTarget)
}

pub(super) fn counted_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (recipients, amount) = from_source(operation)?;
    let predicate = target(single_announced_target(announcement)?, recipients)?;
    Some((
        crate::compiler_triggers::enter_draw::source_entry_effects(
            vec![counted_damage(amount)?],
            vec![one(predicate)],
        ),
        "trigger.source_enters_target_damage",
        "trigger.source_entry_target_damage",
    ))
}

pub(super) fn sacrificed_power_spell(spell: &ir::Ability, cost_ordinal: usize) -> Option<Lowered> {
    let ir::Ability::Spell { announcement, body } = spell else {
        return None;
    };
    let (predicate, damage) =
        sacrificed_power_effect(announcement, super::single_operation(body)?, cost_ordinal)?;
    Some((
        crate::ability_spec::spell_effects(vec![one(predicate)], vec![damage], None),
        "spell.targeted_damage",
        "damage.targeted_numeric",
    ))
}

pub(super) fn sacrificed_power_effect(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    cost_ordinal: usize,
) -> Option<(TargetSpecPredicate, EffectSpec)> {
    let (recipients, amount) = from_source(operation)?;
    if !matches!(
        super::spell_cost::casting_cost_object_property(amount, cost_ordinal),
        Some(ir::Property::Power)
    ) {
        return None;
    }
    Some((
        target(single_announced_target(announcement)?, recipients)?,
        EffectSpec::ObjectValueChange {
            object: EffectRecipient::AdditionalCostObject,
            player: EffectRecipient::Target,
            value: crate::ObjectNumericValue::Power,
            proposal: crate::ProposalKind::Damage,
            divisor: 1,
        },
    ))
}

pub(super) fn remove_damaged_keyword(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, Instruction::Effect, ObjectRef,
        Operand, Operation,
    };
    let [
        Effect {
            operation: damage, ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(affected),
                    changes,
                    duration: Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let target = super::single_target(announcement)?;
    let specific = spell_program::creature_filter(target)?;
    let TargetSpecPredicate::PermanentCharacteristics {
        required_keywords, ..
    } = &specific
    else {
        return None;
    };
    let [keyword] = required_keywords.as_slice() else {
        return None;
    };
    let keyword = *keyword;
    let [Change::LosesAbility(operand)] = changes.as_slice() else {
        return None;
    };
    let Operand::Term {
        family,
        form,
        operands,
    } = operand.as_ref()
    else {
        return None;
    };
    if family != "CheckHasable"
        || !operands.is_empty()
        || !first_target(affected)
        || !form.eq_ignore_ascii_case(&keyword.oracle_name().replace(' ', ""))
    {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), ..) = spell(target, damage)? else {
        return None;
    };
    if spell.targets.as_slice() != [one(specific)]
        || !matches!(
            spell.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::DealDamage {
                recipient: EffectRecipient::Target,
                ..
            })]
        )
    {
        return None;
    }
    spell.effects.push(EffectSpec::RemoveKeyword {
        keyword,
        recipient: EffectRecipient::Target,
    });
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.targeted_damage_and_keyword_removal",
        "damage.targeted_keyword_removal",
    ))
}

pub(super) fn graveyard_count_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let (recipients, ir::Expr::Multiply(factor, count)) = from_source(operation)? else {
        return None;
    };
    if !matches!(factor.as_ref(), ir::Expr::Constant(1)) {
        return None;
    }
    let predicate = target(single_announced_target(announcement)?, recipients)?;
    (predicate == TargetSpecPredicate::OpponentPlayer).then_some(())?;
    let card_type = super::resource_triggers::graveyard_count(count)?;
    let effect = EffectSpec::Primitive(EffectPrimitive::DealDamage {
        kind: (),
        amount: NumberExpr::Extension(crate::NumberQuery::GraveyardCardTypeCount(card_type)),
        recipient: EffectRecipient::Target,
    });
    Some((
        crate::compiler_triggers::enter_draw::source_entry_effects(
            vec![effect],
            vec![one(predicate)],
        ),
        "count.graveyard_cards",
        if clause.is_some_and(|clause| clause.starts_with("Undergrowth — ")) {
            "undergrowth.damage"
        } else {
            "graveyard_count.damage"
        },
    ))
}

pub(super) fn death_rider(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr, Instruction, ObjectFilter, ObjectRef, TargetSlot};

    let [Instruction::Effect { operation, .. }, rider] = body.instructions.as_slice() else {
        return None;
    };
    let (recipients, amount) = from_source(operation)?;
    let predicate = target(single_announced_target(announcement)?, recipients)?;
    let (amount, prohibits_regeneration) = match (rider, amount) {
        (Instruction::Effect { operation, .. }, amount)
            if predicate == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
                && matches!(
                    exile_on_death(operation)?,
                    ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0
                    }
                ) =>
        {
            let amount = match amount {
                Expr::Constant(amount) if *amount >= 0 => NumberExpr::Constant(*amount),
                Expr::AnnouncedX => NumberExpr::Variable(NumberVariable::ChosenX),
                _ => return None,
            };
            (amount, false)
        }
        (
            Instruction::If {
                condition:
                    ir::Condition::ObjectMatches {
                        object:
                            ObjectRef::RecipientObject {
                                slot: TargetSlot(0),
                                index: 0,
                            },
                        filter: ObjectFilter::CardType(CardType::Creature),
                    },
                then,
                otherwise,
            },
            Expr::AnnouncedX,
        ) if predicate == TargetSpecPredicate::Any && otherwise.instructions.is_empty() => {
            let [
                Instruction::Effect {
                    operation: regeneration,
                    ..
                },
                Instruction::Effect {
                    operation: exile, ..
                },
            ] = then.instructions.as_slice()
            else {
                return None;
            };
            if !recipient_regeneration_prohibition(regeneration)
                || !matches!(
                    exile_on_death(exile)?,
                    ObjectRef::RecipientObject {
                        slot: TargetSlot(0),
                        index: 0
                    }
                )
            {
                return None;
            }
            (NumberExpr::Variable(NumberVariable::ChosenX), true)
        }
        _ => return None,
    };
    Some(crate::compiler_damage::dying_exile::spell(
        predicate,
        amount,
        prohibits_regeneration,
    ))
}

fn exile_on_death(operation: &ir::Operation) -> Option<&ir::ObjectRef> {
    let ir::Operation::CreateReplacement {
        event:
            ir::ReplacementEvent::ZoneChange {
                objects: ir::ObjectFilter::SameObject(object),
                from: Some(ir::EventZone::Battlefield),
                to: ir::EventZone::Graveyard,
            },
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::EndOfTurn,
        body,
    } = operation
    else {
        return None;
    };
    matches!(
        super::single_operation(body)?,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::SetDestination(ir::Destination::Exile)
        }
    )
    .then_some(object)
}

fn recipient_regeneration_prohibition(operation: &ir::Operation) -> bool {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::RecipientObject {
                slot: ir::TargetSlot(0),
                index: 0,
            })),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Regenerate
        ))]
    )
}

pub(super) fn dealt_damage_regeneration(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Change, Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation};
    let [
        Instruction::Effect { result, operation },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected:
                        ir::EffectSubjects::Objects(ObjectSet::Zone {
                            kind: ir::ObjectKind::Permanent,
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            filter: ObjectFilter::AllOf(filters),
                        }),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::LiveObjects,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (recipients, amount) = from_source(operation)?;
    let ir::Expr::Constant(amount) = amount else {
        return None;
    };
    if *amount <= 0
        || target(single_announced_target(announcement)?, recipients)? != TargetSpecPredicate::Any
        || !matches!(
            changes.as_slice(),
            [Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::Regenerate
            ))]
        )
    {
        return None;
    }
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::DamagedBy(damage),
    ]
    | [
        ObjectFilter::DamagedBy(damage),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    (damage.0 == result.0)
        .then(|| crate::compiler::numeric_effect::damage_regeneration_prohibition(*amount))
}

pub(super) fn activated(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let (recipients, amount) = from_source(operation)?;
    let target = target(single_announced_target(announcement)?, recipients)?;
    let fixed_damage = |amount| {
        EffectSpec::Primitive(EffectPrimitive::DealDamage {
            kind: (),
            amount,
            recipient: EffectRecipient::Target,
        })
    };
    let (effect, syntax, mechanic) = match amount {
        ir::Expr::Constant(amount) if *amount > 0 => (
            fixed_damage(NumberExpr::Constant(*amount)),
            "activated.targeted_damage",
            "damage.targeted_numeric",
        ),
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        } if target == TargetSpecPredicate::AttackingOrBlockingCreature => (
            fixed_damage(NumberExpr::Variable(NumberVariable::Star)),
            "activated.source_power_damage_to_combat_creature",
            "damage.source_power_to_combat_creature",
        ),
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        } if matches!(target, TargetSpecPredicate::Any)
            || target == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]) =>
        {
            (
                fixed_damage(NumberExpr::Variable(NumberVariable::Star)),
                "activated.targeted_damage",
                "damage.targeted_numeric",
            )
        }
        _ => (
            counted_damage(amount)?,
            "activated.targeted_damage",
            "damage.targeted_numeric",
        ),
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: vec![one(target)],
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

pub(super) fn trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    let (recipients, ir::Expr::Constant(amount)) = from_source(operation)? else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    if is_source_death(event) {
        let targeted = match recipients {
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                if unannounced(announcement) =>
            {
                false
            }
            _ if target(single_announced_target(announcement)?, recipients)?
                == TargetSpecPredicate::Any =>
            {
                true
            }
            _ => return None,
        };
        return Some(
            crate::compiler_triggers::source_dies_damage::source_dies_damage(*amount, targeted),
        );
    }
    if is_source_entry(event) {
        return Some(crate::compiler_triggers::entry_damage::targeted_entry(
            source_type,
            target(single_announced_target(announcement)?, recipients)?,
            *amount,
        ));
    }
    let kind = super::trigger_alternatives::SourceEvent::classify(event)?;
    let predicate = target(single_announced_target(announcement)?, recipients)?;
    match kind {
        super::trigger_alternatives::SourceEvent::Attack => Some(
            crate::compiler_triggers::entry_damage::targeted_attack(predicate, *amount),
        ),
        super::trigger_alternatives::SourceEvent::Departure => Some(
            crate::compiler_triggers::entry_damage::targeted_departure(predicate, *amount),
        ),
        super::trigger_alternatives::SourceEvent::Entry
        | super::trigger_alternatives::SourceEvent::Death => None,
    }
}

pub(super) fn from_source(operation: &ir::Operation) -> Option<(&ir::Recipients, &ir::Expr)> {
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients,
        amount,
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    Some((recipients, amount))
}

pub(super) fn source_combat_player(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            recipients: ir::DamageRecipients::Players(ir::PlayerSet::All),
            kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
        })
    )
}

pub(super) fn combat_player_choices(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr::Constant, Instruction, Operation, PlayerRef, PlayerSet};
    if !source_combat_player(event) {
        return None;
    }
    let (effect, syntax, mechanic) = match body.instructions.as_slice() {
        [
            Instruction::Optional {
                body,
                decider: PlayerRef::AbilityController,
            },
        ] if matches!(
            super::single_operation(body),
            Some(Operation::Draw {
                players: PlayerSet::One(PlayerRef::AbilityController),
                amount: Constant(1),
            })
        ) =>
        {
            (
                EffectSpec::OptionalDraw {
                    recipient: crate::EffectRecipient::AbilityController,
                    count: 1,
                },
                "trigger.source_combat_damage_player_may_draw",
                "trigger.source_combat_damage_optional_draw",
            )
        }
        [
            Instruction::Effect {
                operation:
                    Operation::Discard {
                        players: PlayerSet::One(PlayerRef::EventSubject),
                        amount: Constant(1),
                        random: false,
                    },
                ..
            },
        ] => (
            EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
                count: crate::NumberExpr::Constant(1),
                player: crate::EffectRecipient::TriggerEventPlayer,
                chooser: crate::EffectRecipient::TriggerEventPlayer,
            }),
            "trigger.source_damages_player_chosen_discard",
            "trigger.damage_player_chosen_discard",
        ),
        _ => return None,
    };
    Some((
        crate::compiler_triggers::damage_trigger_ast(
            crate::TriggerSubject::SourceCombatDamage,
            Some(TargetSpecPredicate::Player),
            effect,
        ),
        syntax,
        mechanic,
    ))
}
