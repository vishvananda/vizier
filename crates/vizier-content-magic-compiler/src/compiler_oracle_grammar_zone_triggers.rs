//! Lower fixed source zone-change triggers through the existing trigger programs.

use oracle_ir_grammar::model::ir;

use crate::{
    BasicLandType, EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, TriggerEffect, TriggerPlayer,
};

use super::{
    Lowered, casting, characteristics, color, first_target, is_source_entry, single_target,
    spell_program::{self, bounded_count},
    target_domain, target_move,
};

pub(super) fn is_source_death(event: &ir::EventSpec) -> bool {
    matches!(death_subject(event), Some(ir::ObjectRef::Source))
}

pub(super) fn source_entry_or_death_body(ability: &ir::Ability) -> Option<&ir::Program> {
    let ir::Ability::Triggered {
        event: ir::EventSpec::AnyOf(events),
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let [first, second] = events.as_slice() else {
        return None;
    };
    let (entry, death) = if is_source_entry(first) {
        (first, second)
    } else {
        (second, first)
    };
    (super::unannounced(announcement) && is_source_entry(entry) && is_source_death(death))
        .then_some(body)
}

pub(super) fn manifest_on_death(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    is_source_death(event).then_some(())?;
    let count = super::actions::manifest_library_top(super::single_operation(body)?, false)?;
    Some(crate::compiler_manifest::source_dies(
        crate::ability_spec::ManifestSource::LibraryTop,
        count,
    ))
}

pub(super) fn mill_and_recover_land(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Count, EventZone, Expr::Constant, Instruction, LibraryPosition, MovementDestination,
        MovementOrder, ObjectFilter, ObjectKind, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    if !is_source_entry(event) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Mill {
                    players: One(AbilityController),
                    amount: Constant(count),
                },
            ..
        },
        Instruction::Optional {
            body,
            decider: AbilityController,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Card,
                            scope:
                                ZoneScope::Players {
                                    players: One(AbilityController),
                                    zone: EventZone::Graveyard,
                                },
                            filter: ObjectFilter::CardType(CardType::Land),
                        },
                    count: Count::AsManyAsCan(Constant(1)),
                    constraints,
                },
            result,
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination:
                        MovementDestination::Library {
                            position: LibraryPosition::Top,
                            order: MovementOrder::DestinationDefault,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != selected.0
        || !constraints.is_empty()
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(crate::compiler_triggers::entry_mill(
        bounded_count(*count)?,
        true,
    ))
}

pub(super) fn death_subject(event: &ir::EventSpec) -> Option<&ir::ObjectRef> {
    use ir::ObjectFilter::{AllOf, OwnedBy, SameObject};
    let ir::EventSpec::ZoneChange {
        objects,
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    } = event
    else {
        return None;
    };
    match objects {
        SameObject(object) => Some(object),
        AllOf(filters) => match filters.as_slice() {
            [OwnedBy(ir::PlayerSet::All), SameObject(object)]
            | [SameObject(object), OwnedBy(ir::PlayerSet::All)] => Some(object),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn bounce_land(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Instruction::Effect, ObjectFilter as Filter, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    if !is_source_entry(event) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::ChooseObjects {
                    player: ir::PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Zone {
                            kind: ir::ObjectKind::Permanent,
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            filter: Filter::AllOf(filters),
                        },
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
        Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(moved),
                    destination: ir::MovementDestination::OwnersHand(arrival),
                    qualifiers,
                },
            result: returned,
        },
        followup @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != moved.0
        || !constraints.is_empty()
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
    {
        return None;
    }
    if !matches!(
        filters.as_slice(),
        [
            Filter::CardType(CardType::Land),
            Filter::ControlledBy(One(AbilityController))
        ] | [
            Filter::ControlledBy(One(AbilityController)),
            Filter::CardType(CardType::Land)
        ]
    ) {
        return None;
    }
    let followup = match followup {
        [] => None,
        [instruction] => Some(surveil_after_land_return(returned, instruction)?),
        _ => return None,
    };
    Some(crate::compiler_land_entry_return::entry_return(followup))
}

fn surveil_after_land_return(
    returned: &ir::ResultId,
    instruction: &ir::Instruction,
) -> Option<(String, u16)> {
    use ir::{
        Comparison, Condition, EventZone, Expr, Instruction, NumberTest, ObjectFilter as Filter,
        ObjectPhase, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
    };
    let Instruction::If {
        condition:
            Condition::Compare {
                left: Expr::CountObjects(matching),
                test:
                    NumberTest::Compare {
                        comparison: Comparison::Greater,
                        value: Expr::Constant(0),
                    },
            },
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects,
        filter: Filter::AllOf(filters),
    } = matching.as_ref()
    else {
        return None;
    };
    let ([Filter::Subtype(subtype), Filter::Not(source)]
    | [Filter::Not(source), Filter::Subtype(subtype)]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(source.as_ref(), Filter::SameObject(ObjectRef::Source))
        || !matches!(objects.as_ref(), ObjectSet::TransitionWhere {
            result,
            phase: ObjectPhase::Before,
            from: Some(EventZone::Battlefield),
            to: Some(EventZone::Hand),
        } if result.0 == returned.0)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let Operation::Surveil {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount: Expr::Constant(count),
    } = super::single_operation(then)?
    else {
        return None;
    };
    Some((
        target_move::permanent_subtype(subtype)?,
        bounded_count(*count)?,
    ))
}

pub(super) fn end_step_sacrifice(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Comparison, Condition, Expr, NumberTest, PlayerEvent, PlayerRef, PlayerSet};
    let ir::EventSpec::Turn {
        point: ir::TurnPoint::EndStepBegins,
        players,
    } = event
    else {
        return None;
    };
    if !matches!(
        operation,
        ir::Operation::Sacrifice {
            players: PlayerSet::One(PlayerRef::AbilityController),
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None,
        }
    ) {
        return None;
    }
    match (players, condition) {
        (
            PlayerSet::All,
            Condition::Compare {
                left: Expr::CountObjects(objects),
                test:
                    NumberTest::Compare {
                        comparison: Comparison::Equal,
                        value: Expr::Constant(0),
                    },
            },
        ) => Some(crate::compiler_triggers::sacrifice_if_no_permanents(
            super::payment::battlefield_type(objects)?,
        )),
        (PlayerSet::One(PlayerRef::AbilityController), Condition::Not(attacked))
            if matches!(attacked.as_ref(), Condition::Compare {
                left: Expr::EventHistory {
                    event, window: ir::HistoryWindow::ThisTurn, measure: ir::HistoryMeasure::Occurrences,
                },
                test: NumberTest::Compare { comparison: Comparison::GreaterOrEqual, value: Expr::Constant(1) },
            } if matches!(event.as_ref(), ir::EventSpec::Player {
                event: PlayerEvent::Attacks, players: PlayerSet::One(PlayerRef::AbilityController), objects: None,
            })) =>
        {
            Some(crate::compiler_triggers::sacrifice_if_no_attack())
        }
        _ => None,
    }
}

pub(super) fn sacrifice_source(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    entry_choices: &[crate::EntryValueKind],
) -> Option<Lowered> {
    use ir::{
        EventSpec, ObjectFilter::SameObject, ObjectRef, Operand, PlayerRef::AbilityController,
        PlayerSet::One,
    };
    let ir::Operation::Sacrifice {
        players: One(AbilityController),
        objects: ir::ObjectSet::One(sacrificed),
        choose: None,
    } = operation
    else {
        return None;
    };
    match event {
        EventSpec::BecomesTarget {
            objects: SameObject(ObjectRef::Source),
            kind: ir::TargetingKind::SpellOrAbility,
            by,
        } if matches!(sacrificed, ObjectRef::EventSubject | ObjectRef::Source)
            && matches!(by.as_ref(), Operand::Term { family, form, operands }
                if family == "SpellsAndAbilities" && form == "AnySpellOrAbility" && operands.is_empty()) =>
        {
            Some(crate::compiler_target_sacrifice::source_sacrifice())
        }
        EventSpec::Turn {
            point: ir::TurnPoint::EndStepBegins,
            players,
        } if matches!(sacrificed, ObjectRef::Source) => {
            let controller = match players {
                ir::PlayerSet::All => crate::TriggerControllerScope::Any,
                One(AbilityController) => crate::TriggerControllerScope::SourceController,
                _ => return None,
            };
            Some((
                crate::ability_spec::step_trigger_ast(
                    crate::TriggerStep::End,
                    controller,
                    crate::SourceTapCondition::Any,
                    EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
                ),
                "trigger.end_step_sacrifice_source",
                "trigger.end_step_source_sacrifice",
            ))
        }
        EventSpec::State { condition } if matches!(sacrificed, ObjectRef::Source) => Some((
            crate::compiler_triggers::permanent_set_sacrifice(state_permanent_condition(
                condition,
                entry_choices,
            )?),
            "trigger.permanent_set_absence_sacrifice_source",
            "trigger.state_sacrifice_source",
        )),
        _ => None,
    }
}

fn state_permanent_condition(
    condition: &ir::Condition,
    entry_choices: &[crate::EntryValueKind],
) -> Option<EffectCondition> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter, ObjectSet, PlayerRef, PlayerSet};
    if let ir::Condition::Not(positive) = condition
        && let Some(guard) = super::chosen_color::unique_most_common(positive, entry_choices)
    {
        return Some(EffectCondition::Not(Box::new(guard)));
    }
    let ir::Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison,
                value: Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    let negated = match (comparison, value) {
        (Comparison::Equal, 0) => true,
        (Comparison::Greater, 0) | (Comparison::GreaterOrEqual, 1) => false,
        _ => return None,
    };
    let ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    if let ObjectFilter::CardType(kind) = filter {
        let mut selector =
            crate::compiler_permanent_condition::battlefield_selector(None, None, false);
        selector
            .permanent_types
            .push(super::target_move::permanent_type(kind)?);
        let condition = EffectCondition::ObjectSetNonEmpty(Box::new(selector));
        return Some(if negated {
            EffectCondition::Not(Box::new(condition))
        } else {
            condition
        });
    }
    let ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    if let Some(condition) = super::chosen_color::state_presence(filters, entry_choices) {
        return Some(if negated {
            EffectCondition::Not(Box::new(condition))
        } else {
            condition
        });
    }
    let ([
        filter,
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
    ]
    | [
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        filter,
    ]) = filters.as_slice()
    else {
        return None;
    };
    let mut selector = crate::compiler_permanent_condition::battlefield_selector(
        Some(EffectRecipient::AbilityController),
        None,
        false,
    );
    match filter {
        ObjectFilter::CardType(kind) => selector
            .permanent_types
            .push(super::target_move::permanent_type(kind)?),
        ObjectFilter::Subtype(subtype) => {
            if let Some(land) = super::mechanics::land_label(subtype).and_then(|name| {
                BasicLandType::ALL
                    .into_iter()
                    .find(|kind| kind.oracle_name() == name)
            }) {
                selector.permanent_types.push(PermanentType::Land);
                selector
                    .required_subtypes
                    .push(land.oracle_name().to_owned());
            } else if !negated {
                selector.permanent_types.push(PermanentType::Creature);
                selector
                    .required_subtypes
                    .push(super::tokens::creature_subtype(subtype)?.to_owned());
            } else {
                return None;
            }
        }
        _ => return None,
    }
    let condition = EffectCondition::ObjectSetNonEmpty(Box::new(selector));
    Some(if negated {
        EffectCondition::Not(Box::new(condition))
    } else {
        condition
    })
}

pub(super) fn upkeep_damage(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{PlayerRef, PlayerSet};
    let ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players,
    } = event
    else {
        return None;
    };
    let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Players(PlayerSet::One(recipient)),
        amount: ir::Expr::Constant(amount),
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
    if *amount <= 0 {
        return None;
    }
    let (scope, player, syntax, mechanic) = match (players, recipient) {
        (PlayerSet::All, PlayerRef::EventSubject) => (
            crate::TriggerControllerScope::Any,
            TriggerPlayer::ActivePlayer,
            "trigger.each_player_upkeep_damage",
            "trigger.upkeep_active_player_damage",
        ),
        (
            PlayerSet::One(PlayerRef::AbilityController),
            PlayerRef::AbilityController | PlayerRef::EventSubject,
        ) => (
            crate::TriggerControllerScope::SourceController,
            TriggerPlayer::AbilityController,
            "trigger.controller_upkeep_source_damage",
            "trigger.upkeep_ability_controller_damage",
        ),
        _ => return None,
    };
    Some((
        crate::ability_spec::step_trigger_ast(
            crate::TriggerStep::Upkeep,
            scope,
            crate::SourceTapCondition::Any,
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player,
                    amount: *amount,
                },
            },
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn source_death(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet::One};
    if !is_source_death(event) {
        return None;
    }
    let (effect, syntax, mechanic) = match operation {
        Operation::Destroy {
            objects,
            regeneration: true,
        } => {
            use ir::{ObjectFilter as Filter, ObjectHistory, ObjectRef, ObjectWindow};
            let Filter::AllOf(filters) = objects.battlefield_filter()? else {
                return None;
            };
            let ([Filter::Subtype(subtype), history] | [history, Filter::Subtype(subtype)]) =
                filters.as_slice()
            else {
                return None;
            };
            if !matches!(
                history,
                Filter::History {
                    event: ObjectHistory::TappedToPayFor(ObjectRef::EventSubject),
                    window: ObjectWindow::ThisTurn,
                }
            ) {
                return None;
            }
            return Some((
                crate::compiler_triggers::source_dies_destroy_tapped_payment(
                    super::tokens::creature_subtype(subtype)?.to_owned(),
                ),
                "trigger.source_dies_destroy_tapped_payment_subtype",
                "zone.destroy_tapped_payment_subtype",
            ));
        }
        Operation::GainLife {
            players: One(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 && source_type == Some(PermanentType::Creature) => {
            return Some((
                crate::compiler_triggers::source_dies_gain_life(*amount),
                "trigger.source_dies_gain_life",
                "trigger.source_death_controller_life",
            ));
        }
        Operation::Draw {
            players: One(AbilityController),
            amount: Constant(1),
        } => (
            EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            },
            "trigger.source_dies_draw",
            "trigger.source_death_controller_draw",
        ),
        Operation::AddMana {
            players: One(AbilityController),
            mana:
                ir::ManaProduction::Amount {
                    color: kind,
                    amount: Constant(amount),
                },
            restriction: None,
        } => (
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::AddMana {
                    player: TriggerPlayer::AbilityController,
                    color: color(kind)?,
                    amount: u32::from(bounded_count(*amount)?),
                },
            },
            "trigger.source_dies_add_mana",
            "trigger.source_death_controller_mana",
        ),
        _ => return None,
    };
    Some((
        crate::compiler_triggers::source_death_trigger_ast(effect),
        syntax,
        mechanic,
    ))
}

pub(super) fn entry_target_opponent_damage(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        EventSpec, Expr, ObjectFilter as Filter, ObjectRef, PlayerEvent, PlayerRef, PlayerSet,
        Recipients,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    let EventSpec::Player {
        event: PlayerEvent::EntersUnderControl,
        players: PlayerSet::All,
        objects: Some(Filter::AllOf(filters)),
    } = event
    else {
        return None;
    };
    if filters.len() != 3
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        || !filters.iter().any(|filter| {
            matches!(filter, Filter::Not(source)
            if matches!(source.as_ref(), Filter::SameObject(ObjectRef::Source)))
        })
        || !filters.iter().any(|filter| {
            matches!(filter, Filter::AnyOf(options)
            if matches!(options.as_slice(),
                [Filter::CardType(CardType::Artifact), Filter::Subtype(ir_subtype)]
                | [Filter::Subtype(ir_subtype), Filter::CardType(CardType::Artifact)]
                if super::tokens::creature_subtype(ir_subtype) == Some("Villain")))
        })
    {
        return None;
    }
    let target = super::single_announced_target(announcement)?;
    let (Recipients::Players(players), Expr::Constant(amount)) =
        super::damage::from_source(operation)?
    else {
        return None;
    };
    (matches!(target.kind, ir::TargetKind::Player)
        && matches!(target.filter, Filter::Any)
        && matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
        && super::spell_program::first_player(players)
        && *amount > 0)
        .then(|| crate::compiler_triggers::opponent_damage::other_entry(*amount))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet};
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::EntersUnderControl,
        players: PlayerSet::All,
        objects: Some(ir::ObjectFilter::AllOf(filters)),
    } = event
        && super::pump_triggers::other_controlled_creatures(filters)
        && let Operation::GainLife {
            players: PlayerSet::One(AbilityController),
            amount: Constant(amount),
        } = operation
        && *amount > 0
    {
        let syntax = "trigger.other_controlled_creature_entry";
        let mechanic = if clause.is_some_and(|text| text.starts_with("Alliance — ")) {
            "trigger.alliance"
        } else {
            syntax
        };
        return Some((
            crate::compiler_triggers::alliance::entry_trigger(
                Vec::new(),
                vec![EffectSpec::Primitive(EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(*amount),
                    recipient: EffectRecipient::AbilityController,
                })],
                None,
            ),
            syntax,
            mechanic,
        ));
    }
    if !is_source_entry(event) {
        return None;
    }
    let (effect, syntax, mechanic) = match operation {
        Operation::Mill {
            players: PlayerSet::One(AbilityController),
            amount: Constant(count),
        } => (
            EffectPrimitive::Mill {
                count: NumberExpr::Constant(i64::from(bounded_count(*count)?)),
                recipient: EffectRecipient::AbilityController,
            },
            "trigger.source_enters_mill",
            "trigger.source_enters_mill",
        ),
        Operation::Discard {
            players: PlayerSet::OpponentsOf(AbilityController),
            amount: Constant(count),
            random: false,
        } => (
            EffectPrimitive::ChosenDiscard {
                count: NumberExpr::Constant(i64::from(bounded_count(*count)?)),
                player: EffectRecipient::OpponentsOfAbilityController,
                chooser: EffectRecipient::OpponentsOfAbilityController,
            },
            "trigger.source_entry_opponent_discard",
            "discard.each_opponent",
        ),
        _ => return None,
    };
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::Primitive(effect)],
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn targeted_entry_mill(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let target =
        super::activation_targets::player_target(super::single_announced_target(announcement)?)?;
    let ir::Operation::Mill {
        players,
        amount: ir::Expr::Constant(count),
    } = operation
    else {
        return None;
    };
    if !spell_program::first_player(players) {
        return None;
    }
    let effect = EffectSpec::Primitive(EffectPrimitive::Mill {
        count: NumberExpr::Constant(i64::from(bounded_count(*count)?)),
        recipient: EffectRecipient::Target,
    });
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]);
    let crate::AbilityAst::TriggeredEffects { targets, .. } = &mut ast else {
        return None;
    };
    targets.push(crate::ability_spec::one(target));
    Some((
        ast,
        "trigger.source_enters_target_player_mill",
        "trigger.source_enters_target_player_mill",
    ))
}

pub(super) fn targeted_entry_destroy(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let target = single_target(announcement)?;
    let ir::Operation::Destroy {
        objects,
        regeneration: true,
    } = operation
    else {
        return None;
    };
    if !first_target(objects)
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    Some(crate::compiler_triggers::entry_destroy::entry_destroy(
        target_move::destruction_filter(&target.filter)?,
    ))
}

pub(super) fn source_entry(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{Operation, PlayerRef::AbilityController, PlayerSet::One};

    // A graveyard (of any player) is distinct from the source controller's
    // graveyard. Preserve that distinction in the existing zone filter.
    if let ir::EventSpec::ZoneChange {
        objects,
        from: Some(ir::EventZone::Graveyard),
        to: ir::EventZone::Battlefield,
    } = event
    {
        use ir::ObjectFilter::{AllOf, OwnedBy, SameObject};
        let source = match objects {
            SameObject(ir::ObjectRef::Source) => true,
            AllOf(filters) => matches!(
                filters.as_slice(),
                [
                    OwnedBy(ir::PlayerSet::All),
                    SameObject(ir::ObjectRef::Source)
                ] | [
                    SameObject(ir::ObjectRef::Source),
                    OwnedBy(ir::PlayerSet::All)
                ]
            ),
            _ => false,
        };
        if source {
            let (mut ast, syntax, semantics) = entry_life(operation)?;
            let crate::AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
                return None;
            };
            trigger.from_zone = Some(crate::AbilityZone::Graveyard);
            return Some((ast, syntax, semantics));
        }
    }
    if !is_source_entry(event) {
        return None;
    }
    if let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount,
    } = operation
    {
        if let ir::Expr::Constant(amount) = amount {
            let count = u32::try_from(*amount).ok().filter(|count| *count > 0)?;
            return Some(crate::compiler_triggers::enter_draw::entry_draw(count));
        }
        if characteristics::controlled_color_count(amount) {
            return Some(crate::compiler_vivid::entry_draw());
        }
    }
    if spell_program::next_upkeep_draw(operation) {
        return Some((
            crate::compiler_triggers::source_zone_change_effect_ast(
                None,
                Some(crate::AbilityZone::Battlefield),
                crate::compiler_schedule::delayed_draw_effect(),
            ),
            "trigger.source_enters_delayed_draw",
            "turn.schedule_typed_effect",
        ));
    }
    let (effect, syntax) = match operation {
        Operation::Scry {
            players: One(AbilityController),
            amount: ir::Expr::Constant(count),
        } => (
            crate::compiler_ordered_zones::scry_effect(spell_program::bounded_count(*count)?),
            "trigger.source_enters_scry",
        ),
        Operation::Surveil {
            players: One(AbilityController),
            amount: ir::Expr::Constant(count),
        } => (
            crate::compiler_ordered_zones::surveil::effect(spell_program::bounded_count(*count)?),
            "trigger.source_enters_surveil",
        ),
        _ => return entry_life(operation),
    };
    Some((
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            effect,
        ),
        syntax,
        syntax,
    ))
}

fn entry_life(operation: &ir::Operation) -> Option<Lowered> {
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet::One};
    let player = TriggerPlayer::AbilityController;
    let (effect, syntax) = match operation {
        Operation::GainLife {
            players: One(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 => (
            TriggerEffect::GainLife {
                player,
                amount: *amount,
            },
            "trigger.source_enters_gain_life",
        ),
        Operation::GainLife {
            players: One(AbilityController),
            amount,
        } => {
            return casting::multikicker_entry_life(amount);
        }
        Operation::LoseLife {
            players: One(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 => (
            TriggerEffect::LoseLife {
                player,
                amount: *amount,
            },
            "trigger.source_enters_lose_life",
        ),
        _ => return None,
    };
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::TriggerPlayerChange { effect }],
        ),
        syntax,
        "trigger.source_entry_controller_life",
    ))
}
