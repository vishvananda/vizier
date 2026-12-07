//! Cast-event observers and the ordered resolution payments they carry.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    ResolutionPaymentCostSpec, ResolutionPaymentOutcome, ResolutionPaymentRepetition,
    ResolutionPaymentSpec, TargetSpec, TargetSpecPredicate, TriggerControllerScope, TriggerEffect,
    TriggerObservationCondition, TriggerPlayer,
};

use super::{
    Lowered, Source, actions, color, damage, first_target, payment, single_announced_target,
    single_operation, target_domain, target_move, tokens, unannounced,
};

type Outcome = (EffectSpec, Vec<TargetSpec>, &'static str, &'static str);

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::PlayerRef;
    if outside_controller_hand(event) && unannounced(announcement) {
        let operation = single_operation(body)?;
        if let Some((effect, true)) = super::mass_damage::damage(operation, false)
            && !labelled_paradox(source.clause)
        {
            return Some((
                outside_hand_trigger(effect),
                "trigger.cast_outside_hand_each_opponent_damage",
                "damage.cast_each_opponent",
            ));
        }
        let effect = super::counter_doubling::source_effect(operation)?;
        return Some((
            outside_hand_trigger(effect),
            "trigger.cast_outside_hand",
            if labelled_paradox(source.clause) {
                "paradox.counters"
            } else {
                "cast_origin.counters"
            },
        ));
    }
    let (spells, scope, ordinal) =
        if let Some((spells, scope, ordinal)) = super::ordinal_triggers::qualified_cast(event) {
            (spells, scope, Some(ordinal))
        } else {
            let (spells, scope) = cast_subject(event)?;
            (spells, scope, None)
        };
    if let Some((mut ability, syntax, mechanic)) =
        caster_damage(spells, scope, announcement, body, source)
    {
        if let (Some(condition), AbilityAst::TriggeredEffects { trigger, .. }) =
            (ordinal, &mut ability)
        {
            trigger.object_filter = None;
            trigger.observation_condition = Some(condition);
        }
        return Some((ability, syntax, mechanic));
    }
    let qualified = ordinal.is_some();
    let subject = ordinal
        .map(|condition| (TargetSpecPredicate::Spell, Some(condition)))
        .or_else(|| spell_observation(spells));
    let Some((filter, observation)) = subject else {
        if !unannounced(announcement) {
            return None;
        }
        let filter = printed_spell_subtypes(spells, source.clause)?;
        let (effect, syntax, mechanic) = fixed_token(single_operation(body)?, source)?;
        return Some((
            crate::compiler_triggers::spell_cast::spell_cast_trigger_ast(
                filter, scope, None, effect,
            ),
            syntax,
            mechanic,
        ));
    };
    let trigger = |filter, payment, targets, effect| {
        let effect_duration = matches!(effect, EffectSpec::CantBeBlockedUntilEndOfTurn { .. })
            .then_some(crate::EffectDuration::UntilEndOfTurn);
        let mut ability = crate::compiler_triggers::spell_cast::spell_cast_trigger_ast_with_targets(
            filter, scope, payment, targets, effect,
        );
        if let AbilityAst::TriggeredEffects {
            trigger, duration, ..
        } = &mut ability
        {
            trigger.observation_condition = observation;
            if qualified {
                trigger.object_filter = None;
            }
            *duration = effect_duration;
        }
        ability
    };
    if let Some((payer, cost, branch, program)) = payment::optional_payment(&body.instructions) {
        let (payer, (effect, targets, syntax, mechanic)) = match (payer, branch) {
            (PlayerRef::AbilityController, ResolutionPaymentOutcome::Paid) => (
                TriggerPlayer::AbilityController,
                paid_effect(announcement, program)?,
            ),
            (PlayerRef::EventSubject, ResolutionPaymentOutcome::Declined) => (
                TriggerPlayer::SubjectController,
                unpaid_effect(announcement, program)?,
            ),
            _ => return None,
        };
        return Some((
            trigger(
                filter,
                Some(ResolutionPaymentSpec {
                    cost: resolution_mana(cost)?,
                    payer,
                    effect_on: branch,
                    repetition: ResolutionPaymentRepetition::Once,
                    preparation_effects: Vec::new(),
                    alternate_effects: Vec::new(),
                }),
                targets,
                effect,
            ),
            syntax,
            mechanic,
        ));
    }
    if filter == TargetSpecPredicate::Spell
        && scope == TriggerControllerScope::SourceController
        && let Some((AbilityAst::SpellEffects(spell), _, mechanic)) = single_operation(body)
            .and_then(|operation| target_move::battlefield_owner_hand(announcement, operation))
    {
        let [effect] = <[_; 1]>::try_from(spell.effects).ok()?;
        return Some((
            trigger(filter, None, spell.targets, effect),
            "trigger.controller_casts_target_return",
            mechanic,
        ));
    }
    let copied = unannounced(announcement)
        .then(|| super::stack_copy::observed_spell(body, reminder))
        .flatten();
    let (effect, syntax, mechanic) =
        copied.or_else(|| ordinary(&filter, scope, announcement, body, source))?;
    Some((trigger(filter, None, Vec::new(), effect), syntax, mechanic))
}

fn resolution_mana(cost: &ir::Cost) -> Option<ResolutionPaymentCostSpec> {
    if let Some(mana) = super::mechanics::fixed_mana(cost) {
        return Some(ResolutionPaymentCostSpec::Fixed(mana));
    }
    let [
        ir::CostPart::ManaWithX {
            mana,
            x:
                Some(ir::Expr::ObjectProperty {
                    object: ir::ObjectRef::Source,
                    property: ir::Property::Power,
                    information: ir::Information::CurrentOrLastKnown,
                }),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    matches!(mana.as_slice(), [ir::ManaSymbol::X]).then_some(
        ResolutionPaymentCostSpec::DynamicGeneric(
            crate::ResolutionNumberExpressionSpec::SourcePower,
        ),
    )
}

fn caster_damage(
    spells: &ir::ObjectFilter,
    scope: TriggerControllerScope,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Expr, PlayerRef, PlayerSet, Recipients};
    if !unannounced(announcement) || source.label.is_some() {
        return None;
    }
    let (Recipients::Players(PlayerSet::One(PlayerRef::EventSubject)), Expr::Constant(amount)) =
        damage::from_source(single_operation(body)?)?
    else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    let (filter, origin, observation_condition) = if let ir::ObjectFilter::Cast {
        by: None,
        from:
            Some(ir::ZoneScope::Players {
                players: PlayerSet::All,
                zone: ir::EventZone::Graveyard,
            }),
    } = spells
    {
        (
            TargetSpecPredicate::Spell,
            Some(crate::AbilityZone::Graveyard),
            None,
        )
    } else {
        let (filter, observation) = spell_observation(spells)
            .or_else(|| Some((printed_spell_subtypes(spells, source.clause)?, None)))?;
        (filter, None, observation)
    };
    let effect = EffectSpec::TriggerPlayerChange {
        effect: TriggerEffect::DealDamage {
            player: TriggerPlayer::EventActor,
            amount: *amount,
        },
    };
    let mut ability =
        crate::compiler_triggers::spell_cast::spell_cast_trigger_ast(filter, scope, None, effect);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ability else {
        return None;
    };
    trigger.from_zone = origin;
    trigger.observation_condition = observation_condition;
    Some((
        ability,
        "trigger.cast_event_player_damage",
        "damage.cast_event_player",
    ))
}

pub(super) fn outside_controller_hand(event: &ir::EventSpec) -> bool {
    use ir::{EventSpec, EventZone, ObjectFilter, ObjectRef, PlayerRef, PlayerSet, SpellEvent};
    let EventSpec::Spell {
        event: SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells: ObjectFilter::Not(filter),
    } = event
    else {
        return false;
    };
    matches!(filter.as_ref(), ObjectFilter::Cast {
        by: None,
        from: Some(ir::ZoneScope::Players {
            players: PlayerSet::One(PlayerRef::CasterOf(spell)),
            zone: EventZone::Hand,
        }),
    } if matches!(spell.as_ref(), ObjectRef::Candidate))
}

pub(super) fn outside_hand_trigger(effect: EffectSpec) -> AbilityAst {
    let mut ast = crate::compiler_triggers::spell_cast_trigger_ast(
        TargetSpecPredicate::Spell,
        TriggerControllerScope::SourceController,
        None,
        effect,
    );
    if let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast {
        trigger.observation_condition =
            Some(crate::TriggerObservationCondition::SpellCastOutsideHand);
    }
    ast
}

pub(super) fn labelled_paradox(clause: Option<&str>) -> bool {
    clause.is_some_and(|clause| clause.starts_with("Paradox — "))
}

pub(super) fn cast_filter(
    event: &ir::EventSpec,
) -> Option<(TargetSpecPredicate, TriggerControllerScope)> {
    let (spells, scope) = cast_subject(event)?;
    Some((spell_filter(spells)?, scope))
}

pub(super) fn cast_subject(
    event: &ir::EventSpec,
) -> Option<(&ir::ObjectFilter, TriggerControllerScope)> {
    use ir::{PlayerRef, PlayerSet};
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells,
    } = event
    else {
        return None;
    };
    let scope = match players {
        PlayerSet::All => TriggerControllerScope::Any,
        PlayerSet::One(PlayerRef::AbilityController) => TriggerControllerScope::SourceController,
        PlayerSet::OpponentsOf(PlayerRef::AbilityController) => {
            TriggerControllerScope::OpponentOfSourceController
        }
        _ => return None,
    };
    Some((spells, scope))
}

pub(super) fn printed_spell_subtypes(
    spells: &ir::ObjectFilter,
    clause: Option<&str>,
) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter;
    let filters = match spells {
        ObjectFilter::AnyOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let (subject, _) = clause?.split_once(", ")?;
    let mut printed = filters
        .iter()
        .map(|filter| {
            let ObjectFilter::Subtype(subtype) = filter else {
                return None;
            };
            let label = match subtype {
                SubType::Arcane => "Arcane",
                kind => tokens::creature_subtype(kind)?,
            };
            Some((subject.find(label)?, label.to_owned()))
        })
        .collect::<Option<Vec<_>>>()?;
    if printed.is_empty() {
        return None;
    }
    printed.sort_unstable_by_key(|entry| entry.0);
    Some(TargetSpecPredicate::SpellSubtypes(
        printed.into_iter().map(|(_, subtype)| subtype).collect(),
    ))
}

fn spell_filter(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter;
    Some(match filter {
        ObjectFilter::Any => TargetSpecPredicate::Spell,
        ObjectFilter::Color(kind) => TargetSpecPredicate::SpellColor(color(kind)?),
        ObjectFilter::CardType(CardType::Instant) => {
            TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned()])
        }
        ObjectFilter::CardType(CardType::Sorcery) => {
            TargetSpecPredicate::SpellCardTypes(vec!["Sorcery".to_owned()])
        }
        ObjectFilter::AnyOf(filters) => {
            let mut types = filters
                .iter()
                .map(|filter| {
                    let ObjectFilter::CardType(kind) = filter else {
                        return None;
                    };
                    target_move::zone_card_type_name(kind)
                })
                .collect::<Option<Vec<_>>>()?;
            types.sort_unstable();
            types.dedup();
            if types.is_empty() {
                return None;
            }
            TargetSpecPredicate::SpellCardTypes(types)
        }
        ObjectFilter::CardType(kind) => {
            TargetSpecPredicate::SpellType(target_move::permanent_type(kind)?)
        }
        ObjectFilter::Not(not)
            if matches!(not.as_ref(), ObjectFilter::CardType(CardType::Creature)) =>
        {
            TargetSpecPredicate::SpellNoncreature
        }
        _ => return None,
    })
}

fn spell_observation(
    filter: &ir::ObjectFilter,
) -> Option<(TargetSpecPredicate, Option<TriggerObservationCondition>)> {
    if let Some(condition) = spell_condition(filter) {
        return Some((TargetSpecPredicate::Spell, Some(condition)));
    }
    if let ir::ObjectFilter::AllOf(terms) = filter {
        let [left, right] = terms.as_slice() else {
            return None;
        };
        return spell_condition(left)
            .and_then(|condition| Some((spell_filter(right)?, Some(condition))))
            .or_else(|| Some((spell_filter(left)?, Some(spell_condition(right)?))));
    }
    Some((spell_filter(filter)?, None))
}

fn spell_condition(filter: &ir::ObjectFilter) -> Option<TriggerObservationCondition> {
    use TriggerObservationCondition::{SpellCardProperty, SpellManaValueAtMost};
    use ir::{ObjectFilter, ObjectState};
    use vizier_rules::CardProperty;

    Some(match filter {
        ObjectFilter::State(ObjectState::HasX) => {
            SpellCardProperty(CardProperty::ManaCostContainsX)
        }
        ObjectFilter::State(ObjectState::DoubleFaced) => {
            SpellCardProperty(CardProperty::DoubleFaced)
        }
        ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(maximum),
                },
        } => SpellManaValueAtMost(u32::try_from(*maximum).ok()?),
        _ => return None,
    })
}

fn paid_effect(announcement: &ir::Announcement, program: &ir::Program) -> Option<Outcome> {
    if unannounced(announcement) {
        if let Some(effect) = single_operation(program).and_then(payment::controller_gain_or_draw) {
            let (syntax, mechanic) = if matches!(effect, EffectSpec::TriggerPlayerDraw { .. }) {
                (
                    "trigger.spell_cast_may_pay_draw",
                    "trigger.spell_cast_may_pay_draw",
                )
            } else {
                (
                    "trigger.spell_cast_may_pay_gain_life",
                    "trigger.resolution_optional_mana_payment",
                )
            };
            return Some((effect, Vec::new(), syntax, mechanic));
        }
        return Some((
            chosen_discard(program)?,
            Vec::new(),
            "trigger.spell_cast_may_pay_chosen_discard",
            "trigger.spell_cast_may_pay_chosen_discard",
        ));
    }
    let target = single_announced_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(target.filter, ir::ObjectFilter::Any)
        || target.players.is_some()
        || !matches!(single_operation(program)?, ir::Operation::SetTapped { objects, tapped: false } if first_target(objects))
    {
        return None;
    }
    Some((
        EffectSpec::SetTapped {
            tapped: false,
            recipient: EffectRecipient::Target,
        },
        vec![crate::ability_spec::one(TargetSpecPredicate::Permanent)],
        "trigger.spell_cast_may_pay_untap_target",
        "trigger.resolution_optional_mana_payment",
    ))
}

fn unpaid_effect(announcement: &ir::Announcement, program: &ir::Program) -> Option<Outcome> {
    use ir::{Expr::Constant, PlayerRef::EventSubject, PlayerSet::One, Recipients};
    if !unannounced(announcement) {
        return None;
    }
    if let Some((Recipients::Players(One(EventSubject)), Constant(amount))) =
        single_operation(program).and_then(damage::from_source)
    {
        return (*amount > 0).then_some((
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::SubjectController,
                    amount: *amount,
                },
            },
            Vec::new(),
            "trigger.spell_cast_damage_unless_paid",
            "trigger.spell_cast_controller_damage_unless_paid",
        ));
    }
    Some((
        optional_draw(program).or_else(|| {
            single_operation(program).and_then(super::draw_triggers::mandatory_controller_draw)
        })?,
        Vec::new(),
        "trigger.spell_cast_may_draw_unless_paid",
        "trigger.spell_cast_may_draw_unless_paid",
    ))
}

fn optional_draw(program: &ir::Program) -> Option<EffectSpec> {
    use ir::{Instruction, PlayerRef::AbilityController, PlayerSet};
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    matches!(
        single_operation(body)?,
        ir::Operation::Draw {
            players: PlayerSet::One(AbilityController),
            amount: ir::Expr::Constant(1),
        }
    )
    .then_some(EffectSpec::OptionalDraw {
        count: 1,
        recipient: EffectRecipient::AbilityController,
    })
}

fn ordinary(
    filter: &TargetSpecPredicate,
    scope: TriggerControllerScope,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<(EffectSpec, &'static str, &'static str)> {
    use ir::{ObjectRef, ObjectSet, Operation};
    if !unannounced(announcement) {
        return None;
    }
    if *filter == TargetSpecPredicate::SpellType(PermanentType::Enchantment)
        && scope == TriggerControllerScope::SourceController
        && let Some(effect) = optional_draw(body)
    {
        return Some((
            effect,
            "trigger.spell_cast_may_draw",
            "trigger.resolution_optional_draw",
        ));
    }
    let operation = single_operation(body)?;
    if let Operation::Counter {
        objects: ObjectSet::One(ObjectRef::EventSubject | ObjectRef::EventStackObject),
        destination: ir::MovementDestination::OwnersGraveyard(arrival),
        destination_when: None,
    } = operation
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
    {
        return Some((
            EffectSpec::CounterTarget(crate::EffectRecipient::TriggerEventObject),
            "trigger.counter_observed_spell",
            "stack.counter_observed_spell",
        ));
    }
    if let Some((effect, true)) = super::mass_damage::damage(operation, false) {
        return Some((
            effect,
            "trigger.spell_cast_each_opponent_damage",
            "damage.cast_each_opponent",
        ));
    }
    if let Some(ir::KeywordAction::Populate { times: None }) = actions::controller_action(operation)
        && *filter == TargetSpecPredicate::Spell
        && scope == TriggerControllerScope::SourceController
    {
        let mechanic = source
            .clause
            .and_then(|clause| {
                let start = source.text.find(clause)?;
                Some(crate::compiler_token::treasure::reminder_mechanic(
                    clause,
                    source.text,
                    start,
                    "object.populate",
                ))
            })
            .unwrap_or("object.populate");
        return Some((
            EffectSpec::Populate {
                times: NumberExpr::Constant(1),
            },
            "trigger.spell_cast_populate",
            mechanic,
        ));
    }
    if let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
        && let Some(effect) =
            super::activation_targets::source_unblockable(announcement, objects, changes)
    {
        return Some((
            effect,
            "trigger.spell_cast_source_unblockable",
            "combat.cant_be_blocked_until_end_of_turn",
        ));
    }
    if let Operation::PutCounters { placements } = operation
        && scope != TriggerControllerScope::SourceController
        && matches!(placements.as_slice(), [ir::CounterPlacement {
            kind, amount: ir::Expr::Constant(1), selection: None,
            recipients: ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
        }] if super::permanents::counter(kind) == Some(crate::CounterKind::PlusOnePlusOne))
    {
        return Some((
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(crate::CounterKind::PlusOnePlusOne),
                amount: crate::CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Source,
            }),
            "trigger.spell_cast_counter_source",
            "trigger.spell_cast_source_counter",
        ));
    }
    fixed_token(operation, source)
}

fn fixed_token(
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<(EffectSpec, &'static str, &'static str)> {
    let (effect, _, _) = tokens::creation(operation, source.clause)?;
    Some((
        effect,
        "trigger.spell_cast_defined_token",
        "object.create_token",
    ))
}

fn chosen_discard(program: &ir::Program) -> Option<EffectSpec> {
    use ir::{
        Count, EventZone, Expr, Instruction::Effect, ObjectFilter, ObjectKind, ObjectSet,
        Operation, PlayerRef, PlayerSet, ZoneScope,
    };
    let [
        Effect {
            result: observed,
            operation:
                Operation::LookAt {
                    player: PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Zone {
                            scope:
                                ZoneScope::Players {
                                    players: PlayerSet::One(PlayerRef::EventSubject),
                                    zone: EventZone::Hand,
                                },
                            kind: ObjectKind::Card,
                            filter: ObjectFilter::Any,
                        },
                },
        },
        Effect {
            result: selected,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::EventSubject)),
                        },
                    count: Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::DiscardObjects {
                    objects: ObjectSet::Selected(discarded),
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let ObjectSet::InZone {
        objects,
        zone: EventZone::Hand,
    } = objects.as_ref()
    else {
        return None;
    };
    if selected.0 != discarded.0
        || !constraints.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::Observed(receipt) if receipt.0 == observed.0)
    {
        return None;
    }
    Some(EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
        count: NumberExpr::Constant(1),
        player: EffectRecipient::TriggerEventPlayer,
        chooser: EffectRecipient::AbilityController,
    }))
}
