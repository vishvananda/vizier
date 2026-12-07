//! Explicit resolution choices keep their decider and captured subject.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    EffectCondition, EffectRecipient, EffectSpec, PermanentType, SourceTapCondition,
    TargetSpecPredicate, TriggerConditionSpec, TriggerControllerScope, TriggerStep, ability_spec,
    compiler_triggers,
};

use super::{
    Lowered, Source as PrintedSource, aura, creature_permanent, is_source_entry, single_operation,
    single_target, target_domain, unannounced,
};

use ir::{
    EventSpec, Expr::Constant, ObjectEvent, ObjectFilter as Filter, ObjectRef, ObjectSet,
    Operation, PlayerRef, PlayerRef::AbilityController, PlayerSet::One,
};

pub(super) fn optional(body: &ir::Program) -> Option<(&PlayerRef, &ir::Program)> {
    let [ir::Instruction::Optional { decider, body }] = body.instructions.as_slice() else {
        return None;
    };
    Some((decider, body))
}

pub(super) fn controller_optional(body: &ir::Program) -> Option<&ir::Program> {
    let (AbilityController, body) = optional(body)? else {
        return None;
    };
    Some(body)
}

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
    source: PrintedSource<'_>,
) -> Option<Lowered> {
    let (decider, body) = optional(body)?;
    let operation = single_operation(body)?;
    if unannounced(announcement)
        && source_attacks(event)
        && matches!((decider, operation),
            (PlayerRef::DefendingPlayerOf(defender), Operation::Draw {
                players: One(PlayerRef::DefendingPlayerOf(recipient)), amount: Constant(1),
            }) if matches!(defender.as_ref(), ObjectRef::Source) && matches!(recipient.as_ref(), ObjectRef::Source))
    {
        return Some(compiler_triggers::ice::defending_player_may_draw());
    }
    if !matches!(decider, AbilityController) {
        return None;
    }
    if unannounced(announcement) {
        return tap_gain_life(event, operation)
            .or_else(|| cast_counter(event, operation, source.clause))
            .or_else(|| targeted_airbend(event, operation))
            .or_else(|| super::transform::optional_controlled_entry(event, operation));
    }
    if is_source_entry(event)
        && creature_permanent(single_target(announcement)?)
        && matches!(
            operation,
            Operation::Keyword {
                actor: One(AbilityController),
                action: ir::KeywordAction::Goad {
                    object: ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0
                    }
                },
            }
        )
    {
        return Some(crate::compiler_goad::source_entry_optional_goad());
    }
    (aura_host?.creature() && attached_combat_damage(event))
        .then(|| returns_creature(announcement, operation))
        .flatten()
}

pub(super) fn entry_payment(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use crate::{
        ResolutionPaymentCostSpec, ResolutionPaymentOutcome, ResolutionPaymentRepetition,
        ResolutionPaymentSpec, TriggerPlayer,
    };
    if !is_source_entry(event) || !unannounced(announcement) {
        return None;
    }
    let (AbilityController, cost, outcome, branch) =
        super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let operation = single_operation(branch)?;
    let (effect, syntax, mechanic) = match (outcome, operation) {
        (
            ResolutionPaymentOutcome::Declined,
            Operation::Keyword {
                actor: One(AbilityController),
                action:
                    ir::KeywordAction::Blight {
                        amount: Constant(amount),
                    },
            },
        ) => (
            EffectSpec::PerformBlight {
                amount: super::spell_program::bounded_count(*amount)?,
            },
            "trigger.entry_pay_or_controlled_creature_counter_placement",
            "counter.controlled_creature_minus_one",
        ),
        (ResolutionPaymentOutcome::Paid, _) => {
            let (effect, None) = super::role_tokens::token(announcement, operation)? else {
                return None;
            };
            (
                effect,
                "trigger.source_enters_pay_attached_token",
                "object.create_attached_token",
            )
        }
        _ => return None,
    };
    let mut ast = compiler_triggers::source_zone_change_effect_ast(
        None,
        Some(crate::AbilityZone::Battlefield),
        effect,
    );
    let crate::AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.resolution_payment = Some(ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::Fixed(super::mechanics::fixed_mana(cost)?),
        payer: TriggerPlayer::AbilityController,
        effect_on: outcome,
        repetition: ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Some((ast, syntax, mechanic))
}

pub(super) fn draw_step_payment(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    use crate::ResolutionPaymentOutcome::{Declined, Paid};
    use ir::{CostPart, Count, Instruction::Effect, MovementDestination, ObjectWindow, ZoneScope};
    fn hand(objects: &ObjectSet) -> Option<&Filter> {
        let ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope:
                ZoneScope::Players {
                    players: One(AbilityController),
                    zone: ir::EventZone::Hand,
                },
            filter,
        } = objects
        else {
            return None;
        };
        Some(filter)
    }
    if !matches!(
        event,
        EventSpec::Turn {
            point: ir::TurnPoint::DrawStepBegins,
            players: One(AbilityController)
        }
    ) {
        return None;
    }
    let (AbilityController, cost, Paid, branch) =
        super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        CostPart::Draw {
            count: Constant(draw_count),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects: selected_hand,
                    count: Count::AsManyAsCan(Constant(choose_count)),
                    constraints,
                },
        },
        ir::Instruction::ForEachObject {
            objects,
            binding,
            body,
        },
    ] = branch.instructions.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty()
        || !matches!(
            hand(selected_hand)?,
            Filter::History {
                event: ir::ObjectHistory::Drawn(None),
                window: ObjectWindow::ThisTurn
            }
        )
        || !matches!(hand(objects)?, Filter::InSet(chosen)
            if matches!(chosen.as_ref(), ObjectSet::Selected(selection) if selection.0 == result.0))
    {
        return None;
    }
    let (AbilityController, per_card, Declined, branch) =
        super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [CostPart::Life(Constant(life_cost))] = per_card.parts.as_slice() else {
        return None;
    };
    let Operation::Move {
        objects: ObjectSet::One(ObjectRef::Bound(object)),
        destination:
            MovementDestination::Library {
                position: ir::LibraryPosition::Top,
                order: ir::MovementOrder::DestinationDefault,
                arrival,
            },
        qualifiers,
    } = single_operation(branch)?
    else {
        return None;
    };
    if object.0 != binding.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(crate::compiler_draw_choose_cards::settle_drawn_cards(
        super::spell_program::bounded_count(*draw_count)?,
        super::spell_program::bounded_count(*choose_count)?,
        u32::try_from(*life_cost).ok().filter(|n| *n > 0)?,
    ))
}

pub(super) fn opponent_subtype_tap(event: &EventSpec) -> Option<String> {
    let EventSpec::Object {
        event: ObjectEvent::BecomesTapped,
        objects: Filter::AllOf(filters),
    } = event
    else {
        return None;
    };
    let ([
        Filter::Subtype(subtype),
        Filter::ControlledBy(ir::PlayerSet::OpponentsOf(AbilityController)),
    ]
    | [
        Filter::ControlledBy(ir::PlayerSet::OpponentsOf(AbilityController)),
        Filter::Subtype(subtype),
    ]) = filters.as_slice()
    else {
        return None;
    };
    super::target_move::permanent_subtype(subtype)
}

fn tap_gain_life(event: &EventSpec, operation: &Operation) -> Option<Lowered> {
    let Operation::GainLife {
        players: One(AbilityController),
        amount: Constant(amount),
    } = operation
    else {
        return None;
    };
    (*amount > 0).then_some(())?;
    Some((
        ability_spec::opponent_subtype_controller_may_gain_life(
            opponent_subtype_tap(event)?,
            *amount,
        ),
        "trigger.opponent_subtype_becomes_tapped_may_gain_life",
        "trigger.opponent_permanent_tap_controller_may_gain_life",
    ))
}

fn targeted_airbend(event: &EventSpec, operation: &Operation) -> Option<Lowered> {
    let EventSpec::BecomesTarget {
        objects: Filter::AllOf(filters),
        kind: ir::TargetingKind::SpellOrAbility,
        by,
    } = event
    else {
        return None;
    };
    if !super::pump_triggers::other_controlled_creatures(filters)
        || !matches!(by.as_ref(), ir::Operand::Term { family, form, operands }
            if family == "SpellsAndAbilities" && form == "AnySpellOrAbility" && operands.is_empty())
        || !matches!(
            operation,
            Operation::Keyword {
                actor: One(AbilityController),
                action: ir::KeywordAction::Airbend {
                    object: ObjectRef::EventSubject
                },
            }
        )
    {
        return None;
    }
    Some(crate::compiler_airbend::optional_targeted_subject(
        crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            crate::TargetSpecControllerRelation::SourceController,
        ),
    ))
}

fn cast_counter(event: &EventSpec, operation: &Operation, clause: Option<&str>) -> Option<Lowered> {
    let EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: One(AbilityController),
        spells,
    } = event
    else {
        return None;
    };
    let (ObjectSet::One(ObjectRef::Source), counter, 1) = super::counters::placement(operation)?
    else {
        return None;
    };
    Some(compiler_triggers::spell_cast_counter::cast_counter(
        super::cast_observers::printed_spell_subtypes(spells, clause)?,
        counter,
        true,
    ))
}

pub(super) fn attached_combat_damage(event: &EventSpec) -> bool {
    matches!(event, EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent, sources: Filter::SameObject(ObjectRef::AttachedTo(source)),
        recipients: ir::DamageRecipients::Players(ir::PlayerSet::All), kind: ir::DamageKind::Combat,
        grouping: ir::DamageGrouping::SourceRecipient, subject: ir::DamageSubject::Source,
    }) if matches!(source.as_ref(), ObjectRef::Source))
}

fn returns_creature(announcement: &ir::Announcement, operation: &Operation) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), Filter::InZone(zone)]
    | [Filter::InZone(zone), Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(
        zone,
        ir::ZoneScope::Players {
            players: One(AbilityController),
            zone: ir::EventZone::Graveyard
        }
    ) {
        return None;
    }
    let Operation::Move {
        objects:
            ObjectSet::One(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !arrival.states.is_empty() || !arrival.counters.is_empty() || !qualifiers.is_empty() {
        return None;
    }
    compiler_triggers::attached_combat_graveyard_return::returns_creature(
        TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types: vec![PermanentType::Creature],
        },
    )
}

pub(super) fn conditional(
    event: &EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: PrintedSource<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    if let Some(lowered) = pack_tactics(event, condition, body, source.clause) {
        return Some(lowered);
    }
    let body = controller_optional(body)?;
    let operation = single_operation(body)?;
    if source_attacks(event)
        && matches!(condition,
        ir::Condition::ObjectMatches { object: ObjectRef::Source, filter: Filter::Not(state) }
            if matches!(state.as_ref(), Filter::State(ir::ObjectState::Suspected)))
        && matches!(
            operation,
            Operation::KeywordEach {
                actor: One(AbilityController),
                action: ir::ObjectKeywordAction::Suspect,
                objects: ObjectSet::One(ObjectRef::Source),
            }
        )
    {
        return Some((
            crate::compiler_suspect::optional_attack(),
            "object.suspect",
            "object.suspect",
        ));
    }
    morbid_draw(event, condition, operation, source.clause)
}

fn pack_tactics(
    event: &EventSpec,
    condition: &ir::Condition,
    body: &ir::Program,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !source_attacks(event) {
        return None;
    }
    let ir::Condition::PlayerDid {
        event:
            ir::PlayerHistory::AttackedWithTotalPower(
                ir::Comparison::GreaterOrEqual,
                Constant(threshold),
            ),
        player: AbilityController,
        window: ir::ObjectWindow::ThisCombat,
    } = condition
    else {
        return None;
    };
    if *threshold >= 0
        && matches!(
            single_operation(body),
            Some(Operation::Keyword {
                actor: One(AbilityController),
                action: ir::KeywordAction::Venture,
            })
        )
    {
        return Some(compiler_triggers::pack_tactics::trigger(
            *threshold,
            Vec::new(),
            vec![EffectSpec::VentureIntoDungeon],
            None,
            clause.is_some_and(|clause| clause.starts_with("Pack tactics — ")),
        ));
    }
    let body = controller_optional(body)?;
    let [
        ir::Instruction::Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Zone {
                            kind: ir::ObjectKind::Card,
                            scope:
                                ir::ZoneScope::Players {
                                    players: One(AbilityController),
                                    zone: ir::EventZone::Hand,
                                },
                            filter: Filter::AllOf(filters),
                        },
                    count: ir::Count::AsManyAsCan(Constant(1)),
                    constraints,
                },
        },
        ir::Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(chosen),
                    destination:
                        ir::MovementDestination::Battlefield {
                            arrival,
                            controller: ir::EntryController::Player(AbilityController),
                        },
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if *threshold < 0
        || !constraints.is_empty()
        || result.0 != chosen.0
        || !qualifiers.is_empty()
        || !arrival.tapped
        || arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !matches!(
            arrival.states.as_slice(),
            [ir::BattlefieldState::Attacking {
                player: None,
                or_planeswalker: false
            }]
        )
    {
        return None;
    }
    let ([
        Filter::CardType(CardType::Creature),
        Filter::Subtype(subtype),
    ]
    | [
        Filter::Subtype(subtype),
        Filter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    Some(compiler_triggers::pack_tactics::trigger(
        *threshold,
        Vec::new(),
        vec![EffectSpec::HandCreatureCombatEntry {
            subtypes: vec![super::tokens::creature_subtype(subtype)?.to_owned()],
        }],
        None,
        clause.is_some_and(|clause| clause.starts_with("Pack tactics — ")),
    ))
}

fn source_attacks(event: &EventSpec) -> bool {
    matches!(
        event,
        EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: Filter::SameObject(ObjectRef::Source)
        }
    )
}

fn morbid_draw(
    event: &EventSpec,
    condition: &ir::Condition,
    operation: &Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Turn {
            point: ir::TurnPoint::EndStepBegins,
            players: ir::PlayerSet::All
        }
    ) || !matches!(
        operation,
        Operation::Draw {
            players: One(AbilityController),
            amount: Constant(1)
        }
    ) {
        return None;
    }
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Constant(1),
            },
    } = condition
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: Filter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    let mut trigger = ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::CreaturesDiedThisTurn,
    ]));
    Some((
        ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::OptionalDraw {
                count: 1,
                recipient: EffectRecipient::AbilityController,
            }],
        ),
        "trigger.morbid",
        if clause.is_some_and(|clause| clause.starts_with("Morbid — ")) {
            "morbid.trigger"
        } else {
            "death_history.trigger"
        },
    ))
}
