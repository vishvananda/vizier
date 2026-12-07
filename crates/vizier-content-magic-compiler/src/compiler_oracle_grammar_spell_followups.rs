//! Compose ordered spells using the checked first effect and typed follow-up.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    PermanentType, TargetSpecPredicate, ZoneMoveDestination,
    ability_spec::{one, spell_effects},
};

use super::super::{
    Lowered, Source, creature_permanent, first_target, fixed_actions, lone_target_slot,
    single_operation, single_target, target_move, unannounced,
};

pub(super) fn cipher(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation: primary, ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::KeywordEach {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    action: ir::ObjectKeywordAction::Cipher,
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    crate::compiler_cipher::append(super::super::spell(
        announcement,
        primary,
        reminder,
        source,
    )?)
}

pub(super) fn damage_scry(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{Expr, Instruction::Effect, Operation, PlayerRef, PlayerSet};
    let [
        Effect {
            operation: damage @ Operation::DealDamage { .. },
            ..
        },
        Effect {
            operation:
                Operation::Scry {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::Constant(count),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let (spell, _, _) =
        super::super::damage::spell(super::single_announced_target(announcement)?, damage)?;
    crate::compiler::append_damage_scry(spell, super::bounded_count(*count)?)
}

pub(super) fn counter_payment_rider(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{
        Count, Expr::Constant, Instruction, KeywordAction, ObjectFilter, ObjectKind, ObjectSet,
        Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    let (rider, payment) = instructions.split_last()?;
    if announcement.modes.is_some() {
        return None;
    }
    match announcement.targets.as_slice() {
        [spell, suspect]
            if matches!(rider,
                Instruction::Effect {
                    operation: Operation::KeywordEach {
                        actor: One(AbilityController),
                        action: ir::ObjectKeywordAction::Suspect,
                        objects: ObjectSet::Targets(slot),
                    },
                    ..
                } if slot.0 == 1)
                && suspect.slot.0 == 1
                && suspect.chooser.is_none()
                && suspect.players.is_none()
                && suspect.distribute.is_none()
                && suspect.constraints.is_empty()
                && matches!(suspect.count, Count::UpTo(Constant(1)))
                && matches!(suspect.filter, ObjectFilter::CardType(CardType::Creature))
                && super::super::target_domain(
                    suspect,
                    &ObjectKind::Permanent,
                    ir::EventZone::Battlefield,
                ) =>
        {
            crate::compiler_suspect::suspect_after_counter(
                super::super::payment::counter_spell(spell, payment)?.0,
            )
        }
        [spell] => {
            let primary = super::super::payment::counter_spell(spell, payment)?;
            match rider {
                Instruction::Effect {
                    operation:
                        Operation::Keyword {
                            actor: One(AbilityController),
                            action: action @ KeywordAction::Amass { .. },
                        },
                    ..
                } => keyword(primary, action, source),
                Instruction::If {
                    condition,
                    then,
                    otherwise,
                } if otherwise.instructions.is_empty()
                    && source
                        .text
                        .lines()
                        .any(|line| line.starts_with("Spell mastery — ")) =>
                {
                    let condition = super::super::conditions::lower(condition)?;
                    if !matches!(condition, crate::EffectCondition::SourceCountAtLeast {
                        count: crate::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
                        minimum: 2,
                    }) {
                        return None;
                    }
                    let Operation::Scry {
                        players: One(AbilityController),
                        amount: Constant(count),
                    } = single_operation(then)?
                    else {
                        return None;
                    };
                    let AbilityAst::SpellEffects(mut spell) = primary.0 else {
                        return None;
                    };
                    spell.effects.push(EffectSpec::Conditional {
                        condition,
                        effect: Box::new(crate::compiler_ordered_zones::scry_effect(
                            super::bounded_count(*count)?,
                        )),
                        otherwise: None,
                    });
                    Some((
                        AbilityAst::SpellEffects(spell),
                        "spell.spell_mastery_composed",
                        "spell_mastery.composed",
                    ))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub(super) fn matched_counter_targets(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{Count, Expr, Instruction::Effect, ObjectRef, ObjectSet};
    let [first, second] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || [first, second]
            .into_iter()
            .zip(0..)
            .any(|(target, position)| {
                target.slot.0 != position
                    || target.players.is_some()
                    || target.chooser.is_some()
                    || target.distribute.is_some()
                    || !target.constraints.is_empty()
                    || !matches!(target.count, Count::Exactly(Expr::Constant(1)))
            })
    {
        return None;
    }
    let [
        Effect {
            operation: first_counter,
            ..
        },
        Effect {
            operation: second_counter,
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let (first_objects, kind, first_amount) = super::super::counters::placement(first_counter)?;
    let (second_objects, second_kind, second_amount) =
        super::super::counters::placement(second_counter)?;
    if !first_target(first_objects)
        || !matches!(second_objects, ObjectSet::One(ObjectRef::Target { slot, index: 0 }) if slot.0 == 1)
        || kind != second_kind
        || first_amount != 1
        || second_amount != 1
    {
        return None;
    }
    let (AbilityAst::SpellEffects(mut spell), syntax, mechanic) =
        super::super::counters::targeted_spell(first, first_counter)?
    else {
        return None;
    };
    let target = one(super::creature_filter(second)?);
    if spell.targets.as_slice() != [target.clone()] {
        return None;
    }
    spell.targets.push(target);
    spell.effects.push(spell.effects.first()?.clone());
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}

pub(super) fn graveyard_mana_and_life(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{Expr, Instruction::Effect, ObjectFilter, ObjectSet, Operation, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let target = super::single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let [
        Effect {
            result,
            operation:
                Operation::BindValue {
                    value: Expr::CountObjects(objects),
                },
        },
        Effect {
            operation:
                Operation::AddMana {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    restriction: None,
                    mana:
                        ir::ManaProduction::Repeat {
                            amount: Expr::BoundValue(mana),
                            choice: ir::ManaChoiceTiming::Once,
                            production,
                        },
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::BoundValue(life),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players,
            },
        kind: ir::ObjectKind::Card,
        filter: ObjectFilter::AnyOf(types),
    } = objects.as_ref()
    else {
        return None;
    };
    (super::first_player(players)
        && matches!(
            types.as_slice(),
            [
                ObjectFilter::CardType(CardType::Artifact),
                ObjectFilter::CardType(CardType::Creature)
            ] | [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::CardType(CardType::Artifact)
            ]
        )
        && result.0 == mana.0
        && result.0 == life.0
        && matches!(
            production.as_ref(),
            ir::ManaProduction::Amount {
                amount: Expr::Constant(1),
                color: ir::ManaColor::Colorless
            }
        ))
    .then(crate::compiler_resolution_selection::graveyard_mana_and_life)
}

pub(in crate::compiler::oracle_grammar::lowering) fn exile_and_gain_power(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{
        Expr, Information, Instruction::Effect, MovementDestination, ObjectRef, Operation,
        PlayerRef, PlayerSet, Property, TargetSlot,
    };
    let target = single_target(announcement)?;
    if !creature_permanent(target) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Move {
                    objects,
                    destination:
                        MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::ControllerOf(controller_of)),
                    amount:
                        Expr::ObjectProperty {
                            object,
                            property: Property::Power,
                            information: Information::CurrentOrLastKnown,
                        },
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let selected = |object: &ObjectRef| {
        matches!(
            object,
            ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }
        )
    };
    (qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && first_target(objects)
        && selected(controller_of)
        && selected(object))
    .then(crate::compiler_zone_move::exile_target_gain_power)
}

pub(super) fn surveil(
    (primary, syntax, mechanic): Lowered,
    count: u16,
    source: Source<'_>,
) -> Option<Lowered> {
    let AbilityAst::SpellEffects(mut spell) = primary else {
        return None;
    };
    let adjacent = source
        .clause
        .is_some_and(|clause| clause.contains(". Surveil "));
    let presentation = match spell.effects.as_slice() {
        [EffectSpec::Primitive(EffectPrimitive::RevealHandAndChooseDiscard { .. })] => (
            "spell.revealed_nonland_discard_then_surveil",
            if source.text.contains("(Look at") {
                "discard.revealed_nonland.surveil.reminder"
            } else {
                "discard.revealed_nonland.surveil"
            },
        ),
        [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                regeneration_allowed,
            },
        ] if spell.targets.len() == 1 => {
            if adjacent {
                (
                    "spell.destroy_target_then_surveil",
                    "zone.destroy_then_surveil",
                )
            } else if *regeneration_allowed
                && spell.targets[0].predicate
                    == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
            {
                (
                    "spell.destroy_target_then_surveil_clauses",
                    "zone.destroy_then_surveil_clauses",
                )
            } else {
                (syntax, mechanic)
            }
        }
        [EffectSpec::Primitive(EffectPrimitive::MoveTarget(movement))]
            if movement.destination == ZoneMoveDestination::OwnerHand =>
        {
            if adjacent {
                ("spell.move_target_then_surveil", "zone.move_then_surveil")
            } else {
                (syntax, mechanic)
            }
        }
        [
            EffectSpec::Pump { .. }
            | EffectSpec::Primitive(EffectPrimitive::ModifyCharacteristicsOfSet { .. })
            | EffectSpec::CounterTarget(crate::EffectRecipient::Target)
            | EffectSpec::CreateToken { .. },
        ] => (syntax, mechanic),
        _ => return None,
    };
    spell
        .effects
        .push(crate::compiler_ordered_zones::surveil::effect(count));
    Some((
        AbilityAst::SpellEffects(spell),
        presentation.0,
        presentation.1,
    ))
}

pub(super) fn investigate(primary: AbilityAst, rider: AbilityAst) -> Option<Lowered> {
    match (primary, rider) {
        (AbilityAst::SpellEffects(mut first), AbilityAst::SpellEffects(clue))
            if first.targets.is_empty()
                && matches!(
                    first.effects.as_slice(),
                    [EffectSpec::Primitive(EffectPrimitive::Draw {
                        count: NumberExpr::Constant(1),
                        recipient: EffectRecipient::AbilityController,
                    })]
                ) =>
        {
            first.effects.extend(clue.effects);
            Some((
                AbilityAst::SpellEffects(first),
                "spell.investigate",
                "object.investigate",
            ))
        }
        (primary, rider) => crate::compiler_investigate_rider::investigate_rider(primary, rider),
    }
}

pub(super) fn keyword(
    (primary, syntax, primary_mechanic): Lowered,
    action: &ir::KeywordAction,
    source: Source<'_>,
) -> Option<Lowered> {
    let AbilityAst::SpellEffects(mut spell) = primary else {
        return None;
    };
    let (effect, syntax, mechanic) = match action {
        ir::KeywordAction::Proliferate { times: None }
            if spell.targets.is_empty()
                && matches!(
                    spell.effects.as_slice(),
                    [EffectSpec::Primitive(EffectPrimitive::Draw {
                        count: NumberExpr::Constant(count), recipient: EffectRecipient::AbilityController,
                    })] if *count > 0
                ) =>
        {
            (
                EffectSpec::Proliferate {
                    times: NumberExpr::Constant(1),
                },
                "spell.draw_then_proliferate",
                "counter.proliferate",
            )
        }
        ir::KeywordAction::Amass { .. } => {
            let (effect, _, mechanic) = fixed_actions::spell(action, source)?;
            let (syntax, mechanic) =
                amass_presentation(&spell, syntax, primary_mechanic, mechanic, source)?;
            (effect, syntax, mechanic)
        }
        _ => return None,
    };
    spell.effects.push(effect);
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}

fn amass_presentation(
    spell: &crate::SpellEffectSpec,
    syntax: &'static str,
    primary_mechanic: &'static str,
    mechanic: &'static str,
    source: Source<'_>,
) -> Option<(&'static str, &'static str)> {
    match spell.effects.as_slice() {
        [EffectSpec::CounterTarget(crate::EffectRecipient::Target)] if matches!(spell.targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::Spell) => {
            Some((
                "spell.counter_target_then_amass",
                crate::compiler_amass::reminder_mechanic(source.text, "object.amass_after_counter"),
            ))
        }
        [
            EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpression::Constant(1),
                token,
            },
        ] if token.permanent_types == [PermanentType::Artifact]
            && token.subtypes == ["Treasure"] =>
        {
            let mechanic = match (primary_mechanic, mechanic) {
                ("object.create_token.treasure_reminder", "object.amass.reminder") => {
                    "object.amass.treasure_reminder.reminder"
                }
                ("object.create_token.treasure_reminder", "object.amass") => {
                    "object.amass.treasure_reminder"
                }
                _ => mechanic,
            };
            Some((syntax, mechanic))
        }
        [effect] if crate::compiler_amass_composed::supported_effect(effect) => {
            Some((syntax, mechanic))
        }
        _ => None,
    }
}

pub(super) fn discover(
    announcement: &ir::Announcement,
    first: &ir::Operation,
    amount: &ir::Expr,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let primary = match super::spell(announcement, first, reminder, source) {
        Some((AbilityAst::SpellEffects(spell), _, _)) => spell,
        _ => optional_graveyard_return(announcement, first)?,
    };
    let limit = match (amount, primary.effects.as_slice()) {
        (
            ir::Expr::Constant(value),
            [EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
        ) if *value >= 0 => NumberExpr::Constant(*value),
        (
            ir::Expr::Constant(value),
            [EffectSpec::Primitive(EffectPrimitive::MoveTarget(movement))],
        ) if *value >= 0
            && movement.destination == ZoneMoveDestination::OwnerHand
            && movement.granted.is_none()
            && !movement.exile_on_departure =>
        {
            NumberExpr::Constant(*value)
        }
        (
            ir::Expr::ObjectProperty {
                object:
                    ir::ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0,
                    },
                property: ir::Property::ManaValue,
                information: ir::Information::CurrentOrLastKnown,
            },
            [EffectSpec::CounterTarget(crate::EffectRecipient::Target)],
        ) => NumberExpr::Variable(NumberVariable::TargetManaValue),
        _ => return None,
    };
    let mut spell = primary;
    spell.effects.push(EffectSpec::Discover { limit });
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.target_then_discover",
        "casting.discover",
    ))
}

fn optional_graveyard_return(
    announcement: &ir::Announcement,
    first: &ir::Operation,
) -> Option<crate::SpellEffectSpec> {
    let target = lone_target_slot(announcement)?;
    let ir::Operation::Move {
        objects: ir::ObjectSet::Targets(ir::TargetSlot(0)),
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = first
    else {
        return None;
    };
    if !matches!(target.count, ir::Count::UpTo(ir::Expr::Constant(1)))
        || target.players.is_some()
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
    {
        return None;
    }
    let mut target = one(target_move::controller_graveyard(target)?);
    target.minimum = 0;
    let AbilityAst::SpellEffects(spell) = spell_effects(
        vec![target],
        vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
            ZoneMoveDestination::OwnerHand.into(),
        ))],
        None,
    ) else {
        return None;
    };
    Some(spell)
}

pub(super) fn haste_untap_and_upkeep_draw(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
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
    if !first_target(objects) || !creature_permanent(single_target(announcement)?) {
        return None;
    }
    let [
        ir::Change::GrantKeyword(ir::Keyword::Haste),
        ir::Change::GrantAbility(grant),
    ] = changes.as_slice()
    else {
        return None;
    };
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = grant.as_ref()
    else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(mana)] if matches!(mana.as_slice(), [ir::ManaSymbol::Generic(0)]))
        || !matches!(limits, ir::ActivationLimits {
            activators: None, condition: None, keyword: None, modifiers,
            once: true, once_each_turn: false, sorcery: false,
        } if modifiers.is_empty())
        || !matches!(
            single_operation(body),
            Some(ir::Operation::SetTapped {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                tapped: false,
            })
        )
    {
        return None;
    }
    // The grant expires this turn, so the existing per-turn counter enforces
    // the once limit for the whole lifetime of the granted ability.
    Some(crate::compiler_modal::haste_untap_and_upkeep_draw(
        crate::compiler_schedule::delayed_draw_effect(),
    ))
}

pub(super) fn target_power_trample_then_destroy(
    announcement: &ir::Announcement,
    immediate: &ir::Operation,
    delay: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        Change, Duration, EffectEvaluation, EffectSubjects, Expr, Information, Keyword, ObjectRef,
        Operation, Property, TargetSlot,
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: Duration::EndOfTurn,
        evaluation: EffectEvaluation::Snapshot,
    } = immediate
    else {
        return None;
    };
    let [
        Change::GrantKeyword(Keyword::Trample),
        Change::Pump {
            power:
                Expr::ObjectProperty {
                    object:
                        ObjectRef::Target {
                            slot: TargetSlot(0),
                            index: 0,
                        },
                    property: Property::Power,
                    information: Information::CurrentOrLastKnown,
                },
            toughness: Expr::Constant(0),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !creature_permanent(single_target(announcement)?)
        || !first_target(objects)
        || !destroy_attacking_target_at_end_step(delay)
    {
        return None;
    }
    let AbilityAst::SpellEffects(mut spell) =
        crate::compiler_combat_modification::berserk_effects()
    else {
        return None;
    };
    // A casting restriction is carried by its own Oracle Grammar ability.
    spell.casting_restriction = None;
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.ordered_effects",
        "effects.ordered",
    ))
}

fn destroy_attacking_target_at_end_step(operation: &ir::Operation) -> bool {
    use ir::{Condition, EventSpec, Expr, ObjectFilter, ObjectRef, Operation, TargetSlot};
    let Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return false;
    };
    let [
        ir::Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object:
                        ObjectRef::Target {
                            slot: TargetSlot(0),
                            index: 0,
                        },
                    filter: ObjectFilter::Condition(condition),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event: history,
                measure: ir::HistoryMeasure::Occurrences,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return false;
    };
    otherwise.instructions.is_empty()
        && matches!(
            event.as_ref(),
            EventSpec::Turn {
                players: ir::PlayerSet::All,
                point: ir::TurnPoint::EndStepBegins,
            }
        )
        && matches!(
            history.as_ref(),
            EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Candidate),
            }
        )
        && matches!(single_operation(then), Some(Operation::Destroy { objects, regeneration: true })
            if first_target(objects))
}
pub(super) fn tap_then_damage_flying(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> Option<Lowered> {
    use ir::{Count, Expr, Instruction::Effect, ObjectFilter as Filter, ObjectSet, Recipients};
    let target = super::super::lone_target_slot(announcement)?;
    if target.players.is_some()
        || target.kind != ir::TargetKind::Object(ir::ObjectDomain::permanent())
        || !matches!(target.count, Count::Exactly(Expr::AnnouncedX))
        || !matches!(target.filter, Filter::CardType(CardType::Creature))
    {
        return None;
    }
    let [
        Effect {
            operation:
                ir::Operation::SetTapped {
                    objects: ObjectSet::Targets(slot),
                    tapped: true,
                },
            ..
        },
        Effect { operation, .. },
    ] = instructions
    else {
        return None;
    };
    let (Recipients::Objects(objects), Expr::Constant(2)) =
        super::super::damage::from_source(operation)?
    else {
        return None;
    };
    let Some(Filter::AllOf(filters)) = objects.battlefield_filter() else {
        return None;
    };
    (slot.0 == target.slot.0
        && filters.len() == 3
        && filters.iter().any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| matches!(filter, Filter::InSet(objects)
            if matches!(objects.as_ref(), ObjectSet::Targets(referenced) if referenced.0 == slot.0)))
        && filters.iter().any(|filter| matches!(filter, Filter::HasKeyword(keyword)
            if super::super::super::keywords::granted_flag(keyword) == Some(crate::GrantedKeyword::Flying))))
    .then(crate::compiler_tap_damage::tap_creatures_then_damage_flying)
}
