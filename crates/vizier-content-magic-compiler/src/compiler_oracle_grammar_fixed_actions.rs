//! Fixed keyword actions reuse Vizier's existing resolution and choice programs.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, EffectCondition, EffectSpec, NumberExpr, NumberVariable, PermanentType,
    TriggerConditionSpec,
};

use super::{
    Lowered, Source, actions, activation, is_source_entry, single_operation, tokens, unannounced,
    zone_triggers::is_source_death,
};

type LoweredEffect = (EffectSpec, &'static str, &'static str);

pub(super) fn spell(action: &ir::KeywordAction, source: Source<'_>) -> Option<LoweredEffect> {
    use ir::KeywordAction::{Amass, Bolster, Discover, Incubate, ManifestDread, Populate};
    let syntax = match action {
        Incubate { .. } => "spell.incubate",
        Bolster { .. } => "spell.bolster",
        Amass { .. } => "spell.amass",
        Discover {
            amount: ir::Expr::AnnouncedX,
        } => {
            return Some((
                EffectSpec::Discover {
                    limit: NumberExpr::Variable(NumberVariable::ChosenX),
                },
                "spell.discover",
                "casting.discover",
            ));
        }
        Discover { .. } => "spell.discover",
        ManifestDread { times: None } => "spell.manifest_inspected_library_top",
        Populate { .. } => "spell.populate",
        _ => return None,
    };
    let (effect, mechanic) = fixed_effect(action, source)?;
    Some((effect, syntax, mechanic))
}

pub(super) fn activated(
    action: &ir::KeywordAction,
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::KeywordAction::{Adapt, Bolster, Discover, Endure, Incubate, Monstrosity, Populate};
    let syntax = match action {
        Bolster { .. } => "activated.bolster",
        Incubate { .. } => "activated.incubate",
        Endure { .. } => "activated.source_endure",
        Discover { .. } => "activated.discover",
        Adapt { .. } => "activated.adapt",
        Monstrosity { .. } => "activated.monstrosity",
        Populate { .. } => "activated.populate",
        _ => return None,
    };
    let (effect, mechanic) = fixed_effect(action, source)?;
    let (activation, additional) = if matches!(
        action,
        Monstrosity {
            amount: ir::Expr::AnnouncedX,
            ..
        } | Populate {
            times: Some(ir::Expr::AnnouncedX)
        }
    ) {
        (activation::chosen_x_activation(cost, limits)?, None)
    } else {
        activation::fixed_cost(cost, limits)?
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

pub(super) fn graveyard(ability: &ir::Ability, source: Source<'_>) -> Option<Lowered> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(limits, ir::ActivationLimits {
            once: false, once_each_turn: false, sorcery: true, condition: None,
            activators: None, keyword: None, modifiers,
        } if modifiers.is_empty())
    {
        return None;
    }
    let action = actions::controller_action(single_operation(body)?)?;
    let syntax = match action {
        ir::KeywordAction::Incubate { .. } => "activated.incubate",
        ir::KeywordAction::Discover { .. } => "activated.discover",
        _ => return None,
    };
    let (effect, mechanic) = fixed_effect(action, source)?;
    Some((
        crate::ability_spec::activated_effects(
            activation::graveyard_source_exile(cost, limits)?,
            Vec::new(),
            vec![effect],
            None,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    action: &ir::KeywordAction,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::KeywordAction as Action;
    let (effect, mechanic) = match action {
        Action::Incubate {
            amount:
                ir::Expr::ObjectProperty {
                    object: ir::ObjectRef::Source,
                    property: ir::Property::Power,
                    information: ir::Information::CurrentOrLastKnown,
                },
        } if is_source_death(event) => (
            crate::compiler_incubate::with_amount(crate::ResolutionNumberExpression::SourcePower),
            "object.incubate",
        ),
        _ => fixed_effect(action, source)?,
    };
    if matches!(action, Action::Amass { .. })
        && matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Attacks,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: None,
            }
        )
    {
        let (ast, syntax, _) = crate::compiler_amass::controller_attack(effect);
        return Some((ast, syntax, mechanic));
    }
    let entry = is_source_entry(event);
    if !entry && !is_source_death(event) {
        return None;
    }
    let syntax = match (action, entry) {
        (Action::Learn, _) => "trigger.learn",
        (Action::Bolster { .. }, _) => "trigger.bolster",
        (Action::Incubate { .. }, true) => "trigger.source_enters_incubate",
        (Action::Incubate { .. }, false) => "trigger.source_dies_incubate",
        (Action::Discover { .. }, true) => "trigger.source_enters_discover",
        (Action::Discover { .. }, false) => "trigger.source_dies_discover",
        (Action::ManifestDread { .. }, true) => "trigger.source_enters_manifest_dread",
        (Action::ManifestDread { .. }, false) => "trigger.source_dies_manifest",
        (Action::Endure { .. }, true) => "trigger.source_enters_endure",
        (Action::GainEnergy { .. }, true) => "trigger.source_enters_energy",
        (Action::Amass { .. }, false) => "trigger.source_dies_amass",
        _ => return None,
    };
    let ast = if entry {
        crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect])
    } else {
        crate::compiler_triggers::source_death_trigger_ast(effect)
    };
    Some((ast, syntax, mechanic))
}

fn fixed_effect(
    action: &ir::KeywordAction,
    source: Source<'_>,
) -> Option<(EffectSpec, &'static str)> {
    use ir::{
        Expr::Constant,
        KeywordAction::{
            Adapt, Amass, Bolster, Discover, Endure, GainEnergy, Incubate, Learn, ManifestDread,
            Monstrosity, Populate,
        },
    };
    Some(match action {
        Learn => (EffectSpec::Learn, "card_flow.learn"),
        Bolster {
            amount: Constant(amount),
        } => (
            EffectSpec::Bolster {
                amount: u16::try_from(*amount).ok()?,
            },
            crate::compiler_bolster::reminder_mechanic(source.text, "counter.bolster"),
        ),
        Incubate {
            amount: Constant(amount),
        } if *amount >= 0 => (
            crate::compiler_incubate::incubate(*amount),
            "object.incubate",
        ),
        Discover {
            amount: Constant(amount),
        } if *amount >= 0 => (
            EffectSpec::Discover {
                limit: NumberExpr::Constant(*amount),
            },
            "casting.discover",
        ),
        Adapt {
            subject: None | Some(ir::ObjectRef::Source),
            amount: Constant(amount),
        } if *amount >= 0 => (
            crate::compiler_adapt::effect_for_amount(*amount),
            activation_reminder(source, "object.adapt"),
        ),
        Monstrosity {
            subject: None | Some(ir::ObjectRef::Source),
            amount,
        } => (
            EffectSpec::Monstrosity {
                amount: fixed_or_announced(amount)?,
            },
            activation_reminder(source, "object.monstrosity"),
        ),
        Populate { times } => (
            EffectSpec::Populate {
                times: match times {
                    Some(times) => fixed_or_announced(times)?,
                    None => NumberExpr::Constant(1),
                },
            },
            activation_reminder(source, "object.populate"),
        ),
        Endure {
            object: ir::ObjectRef::Source,
            amount: Constant(amount),
        } => (
            crate::compiler_endure::endure(u16::try_from(*amount).ok()?),
            if source.text.lines().any(|line| {
                source
                    .clause
                    .is_some_and(|clause| line.starts_with(clause.trim_end_matches('.')))
                    && line.contains("(Put ")
            }) {
                "object.endure.reminder"
            } else {
                "object.endure"
            },
        ),
        ManifestDread { times: None } => (
            EffectSpec::Manifest {
                source: crate::ability_spec::ManifestSource::Dread,
                count: 1,
            },
            "manifest-dread",
        ),
        GainEnergy {
            amount: Constant(amount),
        } if *amount > 0 && u32::try_from(*amount).is_ok() => (
            EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters {
                counter: crate::CounterKind::Energy,
                amount: *amount,
                recipients: crate::PlayerCounterRecipients::AbilityController,
            }),
            "trigger.source_entry_controller_energy",
        ),
        Amass {
            amount: Constant(amount),
            creature_type,
        } if *amount > 0 => {
            let label = serde_json::to_value(creature_type).ok()?;
            let label = label.as_str()?;
            // The schema uses identifier spelling. The engine registry uses printed names.
            let mut matches = vizier_content_magic::CREATURE_SUBTYPES
                .lines()
                .filter(|name| {
                    name.chars()
                        .filter(char::is_ascii_alphanumeric)
                        .eq(label.chars())
                });
            let subtype = matches.next()?;
            if matches.next().is_some() {
                return None;
            }
            (
                crate::compiler_amass::amass(subtype, u16::try_from(*amount).ok()?),
                crate::compiler_amass::reminder_mechanic(source.text, "object.amass"),
            )
        }
        _ => return None,
    })
}

pub(super) fn conditional_entry(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source_type: Option<PermanentType>,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Condition, Expr, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    if !is_source_entry(event) {
        return None;
    }
    let operation = single_operation(body)?;
    let source_was_cast = matches!(
        condition,
        Condition::ObjectMatches {
            object: ObjectRef::Source,
            filter: ObjectFilter::Cast {
                from: None,
                by: Some(PlayerSet::One(PlayerRef::AbilityController)),
            }
        }
    );
    if source_was_cast
        && super::scoped_activations::controlled_copy_spell(announcement, operation).is_some()
    {
        let mut ast = crate::compiler_triggers::source_entry_trigger_ast(
            Some(TriggerConditionSpec::SourceWasCast),
            None,
            vec![EffectSpec::CopyTargetSpell(crate::SpellCopySpec::Target {
                replacement_colors: None,
            })],
        );
        let AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
            return None;
        };
        targets.push(crate::ability_spec::one(
            crate::TargetSpecPredicate::SpellCardTypesControlledBySourceController(vec![
                "Instant".into(),
                "Sorcery".into(),
            ]),
        ));
        return Some((
            ast,
            "trigger.cast_source_enters_copy_controlled_spell",
            "copy.target_spell_with_optional_new_targets",
        ));
    }
    if !unannounced(announcement) {
        return None;
    }
    if matches!(
        condition,
        Condition::ObjectMatches {
            object: ObjectRef::Source,
            filter: ObjectFilter::Cast {
                from: None,
                by: Some(PlayerSet::One(PlayerRef::AbilityController)),
            }
        }
    ) && let Some(action @ ir::KeywordAction::Discover { .. }) =
        actions::controller_action(operation)
    {
        let (effect, mechanic) = fixed_effect(action, source)?;
        return Some((
            crate::compiler_triggers::source_entry_trigger_ast(
                Some(TriggerConditionSpec::SourceWasCast),
                None,
                vec![effect],
            ),
            "trigger.cast_source_enters_discover",
            mechanic,
        ));
    }
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event: death,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    if !matches!(
        death.as_ref(),
        ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: ObjectFilter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    let (mut ast, _, _) = if matches!(
        actions::controller_action(operation),
        Some(ir::KeywordAction::Investigate { times: None })
    ) {
        actions::triggered(event, operation, source_type, source)?
    } else {
        tokens::triggered(event, operation, reminder, source_type, source.clause)?
    };
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::CreaturesDiedThisTurn,
    ]));
    let mechanic = if source
        .clause
        .is_some_and(|clause| clause.starts_with("Morbid — "))
    {
        "morbid.trigger"
    } else {
        "death_history.trigger"
    };
    Some((ast, "trigger.morbid", mechanic))
}

pub(super) fn survival(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::SecondMainPhaseBegins,
            players: PlayerSet::One(PlayerRef::AbilityController),
        }
    ) || !matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ObjectRef::Source,
            filter: ObjectFilter::Tapped,
        }
    ) {
        return None;
    }
    let (targets, effect) = if unannounced(announcement) {
        (Vec::new(), survival_unannounced(body, source)?)
    } else {
        let operation = single_operation(body)?;
        let target = super::single_announced_target(announcement)?;
        let (objects, kind, amount) = super::counters::placement(operation)?;
        if !super::first_target(objects)
            || !super::target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            )
            || !matches!(target.filter, ObjectFilter::CardType(CardType::Creature))
            || amount <= 0
        {
            return None;
        }
        (
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
            )],
            super::counters::effect(kind, amount, crate::EffectRecipient::Target),
        )
    };
    let text = source.body_for("Survival")?;
    let mechanic = if source.label == Some("Survival") {
        "trigger.survival"
    } else {
        "trigger.second_main_tapped"
    };
    let (_, subject) = text.split_once(", if ")?;
    let (subject, _) = subject.split_once(" is tapped, ")?;
    let syntax = if subject == source.name {
        "trigger.second_main_tapped_named"
    } else if source
        .name
        .split_once(", ")
        .is_some_and(|(short, _)| short == subject)
    {
        "trigger.second_main_tapped_short_named"
    } else {
        "trigger.second_main_tapped"
    };
    Some((
        crate::ability_spec::trigger_ast_with_targets(
            crate::ability_spec::step_trigger_spec(
                crate::TriggerStep::SecondMainPhase,
                crate::TriggerControllerScope::SourceController,
                crate::SourceTapCondition::Tapped,
            ),
            targets,
            vec![effect],
        ),
        syntax,
        mechanic,
    ))
}

fn survival_unannounced(body: &ir::Program, source: Source<'_>) -> Option<EffectSpec> {
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body: choice,
        },
    ] = body.instructions.as_slice()
    else {
        let operation = single_operation(body)?;
        if let ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(count),
        } = operation
        {
            let count = u16::try_from(*count).ok()?;
            return (count > 0).then(|| super::draw_triggers::fixed_draw(i64::from(count)));
        }
        return super::observed_pump::controller_life(operation).or_else(|| {
            let action @ ir::KeywordAction::ManifestDread { times: None } =
                actions::controller_action(operation)?
            else {
                return None;
            };
            Some(fixed_effect(action, source)?.0)
        });
    };
    let ir::ObjectFilter::AnyOf(types) = super::activation::branches::hand_to_battlefield(choice)?
    else {
        return None;
    };
    super::search::all_permanent_types(types).then(|| {
        EffectSpec::Primitive(crate::EffectPrimitive::RegionCardSelection {
            source: vizier_rules::RegionKind::Hand,
            destination: vizier_rules::RegionKind::Battlefield,
            filter: crate::PermanentType::ALL.to_vec(),
        })
    })
}

fn activation_reminder(source: Source<'_>, mechanic: &'static str) -> &'static str {
    let Some(clause) = source.clause else {
        return mechanic;
    };
    source.text.find(clause).map_or(mechanic, |start| {
        crate::compiler_token::treasure::reminder_mechanic(clause, source.text, start, mechanic)
    })
}

fn fixed_or_announced(amount: &ir::Expr) -> Option<NumberExpr> {
    match amount {
        ir::Expr::Constant(amount) if *amount >= 0 => Some(NumberExpr::Constant(*amount)),
        ir::Expr::AnnouncedX => Some(NumberExpr::Variable(NumberVariable::ChosenX)),
        _ => None,
    }
}

pub(super) fn spell_followup(
    (primary, syntax, mechanic): Lowered,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    let action = actions::controller_action(operation)?;
    if matches!(action, ir::KeywordAction::Learn) {
        return crate::compiler_learn::then_learn((primary, syntax, mechanic));
    }
    let AbilityAst::SpellEffects(mut spell) = primary else {
        return None;
    };
    let (effect, mechanic) = fixed_effect(action, source)?;
    let syntax = match (action, spell.effects.as_slice()) {
        (
            ir::KeywordAction::Populate { times: None },
            [EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_))],
        ) => "spell.move_then_populate",
        (
            ir::KeywordAction::Incubate { .. },
            [EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(_))],
        ) => "spell.move_then_incubate",
        (
            ir::KeywordAction::Bolster { .. },
            [
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    recipient: crate::EffectRecipient::AbilityController,
                    ..
                }),
            ],
        ) if spell.targets.is_empty() => "spell.bolster",
        _ => return None,
    };
    spell.effects.push(effect);
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}
