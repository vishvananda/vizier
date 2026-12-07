//! Resolution branches whose conditions and covered effects are explicit in the AST.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
};

use super::super::{
    Lowered, Source, conditions, counter_observers, damage, observed_pump, single_operation,
    tokens, unannounced,
};
use super::bounded_count;

#[path = "compiler_oracle_grammar_combat_target_payment.rs"]
mod combat_target_payment;

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = destruction_rider(announcement, &body.instructions, source)
        .or_else(|| combat_target_payment::lower(announcement, body))
        .or_else(|| life_gain_with_mastery(announcement, &body.instructions, source))
        .or_else(|| addendum_target_pump(announcement, &body.instructions, source))
        .or_else(|| first_strike_and_rampage(announcement, &body.instructions))
    {
        return Some(lowered);
    }
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if unannounced(announcement)
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::State(ir::ObjectState::CastDuringOwnMainPhase),
            }
        )
    {
        return addendum(then, otherwise);
    }
    if unannounced(announcement)
        && matches!(
            condition,
            ir::Condition::PlayerState {
                player: ir::PlayerRef::AbilityController,
                state: ir::PlayerState::CitysBlessing,
            }
        )
    {
        return ascend_blessing_branch(single_operation(then)?, single_operation(otherwise)?);
    }
    let enhanced = single_operation(then)?;
    if otherwise.instructions.is_empty()
        && let Some(lowered) = color_counter(announcement, condition, enhanced)
    {
        return Some(lowered);
    }
    let normal = single_operation(otherwise)?;
    if unannounced(announcement) {
        return ferocious(condition, enhanced, normal)
            .or_else(|| fateful(condition, enhanced, normal, source));
    }
    damage_branch(announcement, condition, enhanced, normal, source)
        .or_else(|| toughness_pump(announcement, condition, enhanced, normal))
}

fn ascend_blessing_branch(enhanced: &ir::Operation, ordinary: &ir::Operation) -> Option<Lowered> {
    let (enhanced_effect, ordinary_effect, duration) = if let (Some(high), Some(low)) =
        (draw_count(enhanced), draw_count(ordinary))
    {
        (draw(high), draw(low), None)
    } else {
        fn pump(operation: &ir::Operation) -> Option<crate::SpellEffectSpec> {
            let ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected:
                    ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ir::ObjectKind::Permanent,
                        filter,
                    }),
                changes,
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::Snapshot,
            } = operation
            else {
                return None;
            };
            if !super::super::activation::controlled_creatures(filter)
                || !matches!(
                    changes.as_slice(),
                    [ir::Change::Pump {
                        power: ir::Expr::Constant(_),
                        toughness: ir::Expr::Constant(_),
                    }]
                )
            {
                return None;
            }
            let (AbilityAst::SpellEffects(spell), ..) = super::global_pump(filter, changes)? else {
                return None;
            };
            Some(spell)
        }
        let high = pump(enhanced)?;
        let low = pump(ordinary)?;
        if high.duration != low.duration || high.effects.len() != 1 || low.effects.len() != 1 {
            return None;
        }
        (
            high.effects[0].clone(),
            low.effects[0].clone(),
            high.duration,
        )
    };
    Some((
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![branch(
                EffectCondition::SourceControllerHasCitysBlessing,
                enhanced_effect,
                Some(ordinary_effect),
            )],
            duration,
        ),
        "spell.ascend_blessing_instead",
        "ascend.controller_designation_if_else",
    ))
}

fn temporary_target_changes(operation: &ir::Operation) -> Option<&[ir::Change]> {
    use ir::{Duration, EffectEvaluation, EffectSubjects, ObjectRef, Operation};
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: Duration::EndOfTurn,
        evaluation: EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    super::super::first_target(objects).then_some(changes.as_slice())
}

fn first_strike_and_rampage(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use super::super::single_target;
    use ir::{Ability, Change, Condition, Expr, Instruction, ObjectFilter as Filter, ObjectRef};
    let (ability, only_if_absent) = match instructions {
        [Instruction::Effect { operation, .. }] => {
            let [
                Change::GrantKeyword(ir::Keyword::FirstStrike),
                Change::GrantAbility(ability),
            ] = temporary_target_changes(operation)?
            else {
                return None;
            };
            (ability.as_ref(), false)
        }
        [
            Instruction::Effect {
                operation: first, ..
            },
            Instruction::Effect {
                operation: second, ..
            },
        ] if matches!(
            temporary_target_changes(first)?,
            [Change::GrantKeyword(ir::Keyword::FirstStrike)]
        ) =>
        {
            (rampage_grant(second)?, false)
        }
        [
            Instruction::Effect {
                operation: first, ..
            },
            Instruction::If {
                condition:
                    Condition::ObjectMatches {
                        object:
                            ObjectRef::Target {
                                slot: ir::TargetSlot(0),
                                index: 0,
                            },
                        filter: Filter::Not(filter),
                    },
                then,
                otherwise,
            },
        ] if matches!(
            temporary_target_changes(first)?,
            [Change::GrantKeyword(ir::Keyword::FirstStrike)]
        ) && matches!(
            filter.as_ref(),
            Filter::HasKeywordFamily(ir::KeywordFamily::Rampage)
        ) && otherwise.instructions.is_empty() =>
        {
            (rampage_grant(single_operation(then)?)?, true)
        }
        _ => return None,
    };
    let Ability::Mechanic {
        mechanic: ir::Mechanic::Rampage,
        amount: Some(Expr::Constant(amount)),
        cost: None,
        filter: None,
    } = ability
    else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    let target = super::creature_filter(single_target(announcement)?)?;
    Some((
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(target)],
            vec![
                EffectSpec::GrantKeyword {
                    keyword: crate::GrantedKeyword::FirstStrike,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::RampageGrant {
                    only_if_absent,
                    amount: *amount,
                    recipient: EffectRecipient::Target,
                    granted_ability_ordinal: 0,
                },
            ],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "spell.grant_first_strike_and_rampage_eot",
        "continuous.grant_first_strike_and_rampage_until_end_of_turn",
    ))
}

fn rampage_grant(operation: &ir::Operation) -> Option<&ir::Ability> {
    let [ir::Change::GrantAbility(ability)] = temporary_target_changes(operation)? else {
        return None;
    };
    Some(ability)
}

fn addendum_target_pump(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: Source<'_>,
) -> Option<Lowered> {
    use super::super::{single_target, target_modifiers};
    use ir::{Change, Condition, Expr, Instruction, ObjectFilter, ObjectRef, ObjectState};
    let [
        Instruction::Effect {
            operation: base, ..
        },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: ObjectRef::Source,
                    filter: ObjectFilter::State(ObjectState::CastDuringOwnMainPhase),
                },
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !source
            .text
            .lines()
            .any(|line| line.starts_with("Addendum — "))
        || !matches!(
            temporary_target_changes(base)?,
            [Change::Pump {
                power: Expr::Constant(_),
                toughness: Expr::Constant(_)
            }]
        )
    {
        return None;
    }
    let [Change::GrantKeyword(keyword)] = temporary_target_changes(single_operation(then)?)? else {
        return None;
    };
    let predicate = super::creature_filter(single_target(announcement)?)?;
    let (AbilityAst::SpellEffects(mut spell), ..) =
        target_modifiers(predicate, temporary_target_changes(base)?)?
    else {
        return None;
    };
    spell.effects.push(branch(
        EffectCondition::SpellCastDuringOwnMainPhase,
        EffectSpec::GrantKeyword {
            recipient: EffectRecipient::Target,
            keyword: super::super::super::keywords::granted_flag(keyword)?,
        },
        None,
    ));
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.addendum",
        "addendum.spell",
    ))
}

fn life_gain_with_mastery(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: Source<'_>,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation: ordinary,
            ..
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    if !unannounced(announcement) || !otherwise.instructions.is_empty() {
        return None;
    }
    let guard = conditions::lower(condition)?;
    let effect = mastery_rider(&guard, single_operation(then)?, source)?;
    Some((
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![controller_life_gain(ordinary)?, branch(guard, effect, None)],
            None,
        ),
        "spell.spell_mastery_composed",
        "spell_mastery.composed",
    ))
}

fn destruction_rider(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: Source<'_>,
) -> Option<Lowered> {
    use super::super::{
        creature_permanent, first_target, single_announced_target, target_domain, target_move,
    };
    use ir::{Instruction, ObjectFilter, ObjectSet, Operation};
    let [
        Instruction::Effect {
            operation: destroy @ Operation::Destroy { .. },
            ..
        },
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let target = single_announced_target(announcement)?;
    if target.players.is_some() {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), ..) = target_move::spell(target, destroy)? else {
        return None;
    };
    let operation = single_operation(then)?;
    let labelled = |label| source.text.lines().any(|line| line.starts_with(label));
    let (guard, effect, syntax, mechanic) = if let ir::Condition::ObjectMatches {
        object,
        filter: ObjectFilter::AllOf(filters),
    } = condition
        && first_target(&ObjectSet::One(object.clone()))
        && filters.len() == 2
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Land)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ObjectFilter::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Snow,)
            )
        })
        && matches!(target.filter, ObjectFilter::CardType(CardType::Land))
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        && matches!(
            destroy,
            Operation::Destroy {
                regeneration: true,
                ..
            }
        ) {
        snow_rider(operation)?
    } else {
        let guard = conditions::lower(condition)?;
        let (effect, syntax, mechanic) = match (&guard, operation) {
            (
                EffectCondition::SourceControllerGainedLifeThisTurn,
                Operation::LoseLife {
                    players,
                    amount: ir::Expr::Constant(amount),
                },
            ) if target_controller(players) && *amount > 0 => (
                EffectSpec::LoseLife {
                    amount: NumberExpr::Constant(*amount),
                    recipient: EffectRecipient::TargetController,
                },
                "spell.infusion_rider",
                if labelled("Infusion — ") {
                    "infusion.destroy_rider"
                } else {
                    "life_gain_history.destroy_rider"
                },
            ),
            _ => (
                mastery_rider(&guard, operation, source)?,
                "spell.spell_mastery_composed",
                "spell_mastery.composed",
            ),
        };
        if !creature_permanent(target) {
            return None;
        }
        (guard, effect, syntax, mechanic)
    };
    spell.effects.push(branch(guard, effect, None));
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}

fn mastery_rider(
    condition: &EffectCondition,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<EffectSpec> {
    spell_mastery_guard(condition, source).then_some(())?;
    match operation {
        ir::Operation::Scry {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } => Some(crate::compiler_ordered_zones::scry_effect(bounded_count(
            *count,
        )?)),
        ir::Operation::Draw { .. } => draw_count(operation).map(draw),
        _ => controller_life_gain(operation),
    }
}

fn spell_mastery_guard(condition: &EffectCondition, source: Source<'_>) -> bool {
    matches!(
        condition,
        EffectCondition::SourceCountAtLeast {
            count: crate::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
            minimum: 2,
        }
    ) && source
        .text
        .lines()
        .any(|line| line.starts_with("Spell mastery — "))
}

fn controller_life_gain(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::GainLife {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(amount),
    } = operation
    else {
        return None;
    };
    (*amount > 0).then(|| controller_gain(*amount))
}

fn target_controller(players: &ir::PlayerSet) -> bool {
    matches!(players, ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
        if matches!(object.as_ref(), ir::ObjectRef::Target { slot: ir::TargetSlot(0), index: 0 }))
}

fn controller_gain(amount: i64) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::LifeGain {
        amount: NumberExpr::Constant(amount),
        recipient: EffectRecipient::AbilityController,
    })
}

fn snow_rider(
    operation: &ir::Operation,
) -> Option<(EffectCondition, EffectSpec, &'static str, &'static str)> {
    use ir::{
        Expr::Constant, ObjectRef::Source, Operation, PlayerRef::AbilityController, PlayerSet::One,
        Recipients,
    };
    let (effect, syntax, mechanic) = match operation {
        Operation::DealDamage {
            source: Source,
            recipients: Recipients::Players(players),
            amount: Constant(1),
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty() && target_controller(players) => (
            EffectSpec::Primitive(EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(1),
                recipient: EffectRecipient::TargetController,
            }),
            "spell.destroy_snow_land_then_damage",
            "zone.destroy_snow_land_then_damage",
        ),
        Operation::GainLife {
            players: One(AbilityController),
            amount: Constant(1),
        } => (
            controller_gain(1),
            "spell.destroy_snow_land_then_life",
            "zone.destroy_snow_land_then_life",
        ),
        _ => return None,
    };
    Some((EffectCondition::TargetIsSnow, effect, syntax, mechanic))
}

fn color_counter(
    announcement: &ir::Announcement,
    condition: &ir::Condition,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Condition, ObjectFilter, ObjectRef, Operation};
    let Condition::ObjectMatches {
        object:
            ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            },
        filter: ObjectFilter::Color(color),
    } = condition
    else {
        return None;
    };
    let target = super::super::single_announced_target(announcement)?;
    if !super::super::target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack) {
        return None;
    }
    let Operation::Counter {
        objects,
        destination: ir::MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = operation
    else {
        return None;
    };
    if !super::super::first_target(objects)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let (predicate, _) = super::counter_target(target)?;
    Some((
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(predicate)],
            vec![branch(
                EffectCondition::TargetHasColor(super::super::color(color)?),
                EffectSpec::CounterTarget(crate::EffectRecipient::Target),
                None,
            )],
            None,
        ),
        "spell.counter_target_if_color",
        "stack.counter_target_if_color",
    ))
}

fn damage_branch(
    announcement: &ir::Announcement,
    condition: &ir::Condition,
    enhanced: &ir::Operation,
    normal: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    let target = super::super::single_announced_target(announcement)?;
    let (ast, ..) = damage::spell(target, normal)?;
    let AbilityAst::SpellEffects(mut spell) = ast else {
        return None;
    };
    let (ast, ..) = damage::spell(target, enhanced)?;
    let AbilityAst::SpellEffects(enhanced) = ast else {
        return None;
    };
    let [ordinary @ EffectSpec::Primitive(EffectPrimitive::DealDamage { .. })] =
        spell.effects.as_slice()
    else {
        return None;
    };
    let [bonus @ EffectSpec::Primitive(EffectPrimitive::DealDamage { .. })] =
        enhanced.effects.as_slice()
    else {
        return None;
    };
    if spell.targets != enhanced.targets {
        return None;
    }
    let labelled = |label| source.text.lines().any(|line| line.starts_with(label));
    let (guard, syntax, mechanic) = if counter_observers::void_history(condition) {
        (
            EffectCondition::VoidCondition,
            "spell.void_instead",
            if labelled("Void — ") {
                "void.instead"
            } else {
                "turn_history.void_instead"
            },
        )
    } else {
        let condition = conditions::lower(condition)?;
        if !matches!(
            condition,
            EffectCondition::SourceCountAtLeast {
                count: crate::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
                minimum: 2,
            }
        ) || !labelled("Spell mastery — ")
        {
            return None;
        }
        (
            condition,
            "spell.spell_mastery_composed",
            "spell_mastery.composed",
        )
    };
    spell.effects = vec![branch(guard, bonus.clone(), Some(ordinary.clone()))];
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}

fn ferocious(
    condition: &ir::Condition,
    enhanced: &ir::Operation,
    normal: &ir::Operation,
) -> Option<Lowered> {
    let threshold =
        crate::compiler::oracle_grammar::lowering::conditions::controlled_creature_power_threshold(
            condition,
        )?;
    Some((
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![branch(
                EffectCondition::ControllerControlsCreaturePowerAtLeast(threshold),
                observed_pump::controller_life(enhanced)?,
                Some(observed_pump::controller_life(normal)?),
            )],
            None,
        ),
        "spell.ferocious_instead",
        "ferocious.instead",
    ))
}

fn fateful(
    condition: &ir::Condition,
    enhanced: &ir::Operation,
    normal: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    let condition @ EffectCondition::SourceControllerLifeAtMost(_) = conditions::lower(condition)?
    else {
        return None;
    };
    let (enhanced, tokens::Recipe::Creature, _) = tokens::creation(enhanced, source.clause)? else {
        return None;
    };
    let (normal, tokens::Recipe::Creature, _) = tokens::creation(normal, source.clause)? else {
        return None;
    };
    let (
        EffectSpec::CreateToken { token: first, .. },
        EffectSpec::CreateToken { token: second, .. },
    ) = (&enhanced, &normal)
    else {
        return None;
    };
    if first != second {
        return None;
    }
    let mechanic = if source
        .text
        .lines()
        .any(|line| line.starts_with("Fateful hour — "))
    {
        "fateful_hour.spell"
    } else {
        "controller_life.spell"
    };
    Some((
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![branch(condition, enhanced, Some(normal))],
            None,
        ),
        "spell.controller_life",
        mechanic,
    ))
}

fn addendum(then: &ir::Program, otherwise: &ir::Program) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Scry {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    amount: ir::Expr::Constant(scry),
                },
            ..
        },
        ir::Instruction::Effect {
            operation: enhanced,
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let count = draw_count(single_operation(otherwise)?)?;
    if draw_count(enhanced)? != count {
        return None;
    }
    let (AbilityAst::SpellEffects(scry), ..) =
        crate::compiler_ordered_zones::scry_spell(bounded_count(*scry)?, false)
    else {
        return None;
    };
    let [scry] = scry.effects.as_slice() else {
        return None;
    };
    let draw = draw(count);
    let condition = EffectCondition::SpellCastDuringOwnMainPhase;
    Some((
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![
                branch(
                    EffectCondition::Not(Box::new(condition.clone())),
                    draw.clone(),
                    None,
                ),
                branch(condition.clone(), scry.clone(), None),
                branch(condition, draw, None),
            ],
            None,
        ),
        "spell.addendum",
        "addendum.spell",
    ))
}

pub(crate) fn draw_count(operation: &ir::Operation) -> Option<u16> {
    let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(count),
    } = operation
    else {
        return None;
    };
    bounded_count(*count)
}

pub(crate) fn draw(count: u16) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::Draw {
        count: NumberExpr::Constant(i64::from(count)),
        recipient: EffectRecipient::AbilityController,
    })
}

pub(crate) fn branch(
    condition: EffectCondition,
    effect: EffectSpec,
    otherwise: Option<EffectSpec>,
) -> EffectSpec {
    EffectSpec::Conditional {
        condition,
        effect: Box::new(effect),
        otherwise: otherwise.map(Box::new),
    }
}

fn toughness_pump(
    announcement: &ir::Announcement,
    condition: &ir::Condition,
    enhanced: &ir::Operation,
    normal: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        Comparison, Condition, Expr, NumberTest, ObjectFilter, ObjectRef, Property, TargetSlot,
    };
    let target = super::super::single_target(announcement)?;
    if !super::super::creature_permanent(target) {
        return None;
    }
    let Condition::ObjectMatches {
        object: ObjectRef::Target {
            slot: TargetSlot(0),
            index: 0,
        },
        filter:
            ObjectFilter::Property {
                property: Property::Toughness,
                test:
                    NumberTest::Compare {
                        comparison: Comparison::GreaterOrEqual,
                        value: Expr::Constant(threshold),
                    },
            },
    } = condition
    else {
        return None;
    };
    let (power, Expr::Constant(high)) = pump_values(enhanced)? else {
        return None;
    };
    let (ordinary_power, Expr::Multiply(left, right)) = pump_values(normal)? else {
        return None;
    };
    let (Expr::Constant(-1), Expr::Subtract(value, subtraction)) = (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    let Expr::Constant(subtraction) = subtraction.as_ref() else {
        return None;
    };
    if power != ordinary_power
        || !matches!(
            value.as_ref(),
            Expr::ObjectProperty {
                object: ObjectRef::Target {
                    slot: TargetSlot(0),
                    index: 0
                },
                property: Property::Toughness,
                information: ir::Information::CurrentOrLastKnown,
            }
        )
    {
        return None;
    }
    Some(crate::compiler_conditional_toughness_pump::toughness_pump(
        *threshold,
        power,
        *high,
        *subtraction,
    ))
}

fn pump_values(operation: &ir::Operation) -> Option<(i64, &ir::Expr)> {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness,
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    super::super::first_target(objects).then_some((*power, toughness))
}
