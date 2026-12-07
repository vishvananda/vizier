//! Uniform damage to selected creatures and player groups.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{spell_effects, trigger_ast};
use crate::{
    AbilityAst, AbilityZone, ActivationSpec, AdditionalCostSpec, EffectPrimitive, EffectRecipient,
    EffectSpec, KeywordConstraint, NumberExpr, NumberVariable, PermanentType, TargetSpecPredicate,
    TriggerControllerScope, TriggerEffect, TriggerPlayer, TriggerSubject,
};

use super::super::keywords::granted_flag;
use super::{Lowered, damage::from_source, is_source_entry, permanents, tokens};

pub(super) fn spell(operation: &ir::Operation, source: super::Source<'_>) -> Option<Lowered> {
    if outside_hand_damage(operation) {
        return Some(crate::compiler_paradox::outside_hand_damage(
            super::cast_observers::labelled_paradox(source.clause),
        ));
    }
    let (effect, opponents) = damage(operation, true)?;
    let (syntax, mechanic) = if opponents {
        ("spell.each_opponent_damage", "damage.each_opponent_numeric")
    } else {
        ("spell.mass_damage", "damage.mass_numeric_selector")
    };
    Some((
        spell_effects(Vec::new(), vec![effect], None),
        syntax,
        mechanic,
    ))
}

fn outside_hand_damage(operation: &ir::Operation) -> bool {
    use ir::{Expr, ObjectFilter as Filter, PlayerRef, PlayerSet, Recipients};
    let Some((Recipients::Union(groups), Expr::Add(left, right))) = from_source(operation) else {
        return false;
    };
    let ((Expr::Constant(1), history) | (history, Expr::Constant(1))) =
        (left.as_ref(), right.as_ref())
    else {
        return false;
    };
    let Expr::EventHistory {
        event,
        measure: ir::HistoryMeasure::Occurrences,
        window: ir::HistoryWindow::ThisTurn,
    } = history
    else {
        return false;
    };
    let ([
        Recipients::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
        Recipients::Objects(objects),
    ]
    | [
        Recipients::Objects(objects),
        Recipients::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
    ]) = groups.as_slice()
    else {
        return false;
    };
    super::cast_observers::outside_controller_hand(event)
        && matches!(
            creature_filter(objects).as_deref(),
            Some([Filter::ControlledBy(PlayerSet::OpponentsOf(
                PlayerRef::AbilityController
            ))])
        )
}

pub(super) fn departure(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    use ir::{EventSpec, Expr, ObjectEvent, ObjectFilter, ObjectRef, Recipients};
    let EventSpec::Object {
        event: ObjectEvent::LeavesBattlefield,
        objects: ObjectFilter::SameObject(ObjectRef::Source),
    } = event
    else {
        return None;
    };
    let (Recipients::Objects(objects), Expr::Constant(amount)) = from_source(operation)? else {
        return None;
    };
    let [ObjectFilter::Subtype(subtype)] = creature_filter(objects)?.as_slice() else {
        return None;
    };
    (*amount > 0).then_some(())?;
    Some(
        crate::compiler_triggers::source_departure::source_leaves_subtype_damage(
            NumberExpr::Constant(*amount),
            tokens::creature_subtype(subtype)?.to_owned(),
        ),
    )
}

pub(super) fn upkeep_historical_damage(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        EventSpec, Expr, PlayerRef::AbilityController, PlayerSet::One, Recipients, TurnPoint,
    };
    if !matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: One(AbilityController)
        }
    ) {
        return None;
    }
    let (Recipients::Union(recipients), Expr::Constant(amount)) = from_source(operation)? else {
        return None;
    };
    let ([Recipients::Players(players), Recipients::Objects(objects)]
    | [Recipients::Objects(objects), Recipients::Players(players)]) = recipients.as_slice()
    else {
        return None;
    };
    (*amount > 0 && historical_opponents(players) && historical_planeswalkers(objects))
        .then(|| crate::compiler_triggers::damage_history::upkeep_historical_damage(*amount))
}

fn historical_opponents(players: &ir::PlayerSet) -> bool {
    use ir::{DamageRecipients, PlayerRef, PlayerSet};
    let PlayerSet::Intersection(sets) = players else {
        return false;
    };
    let ([
        PlayerSet::OpponentsOf(PlayerRef::AbilityController),
        PlayerSet::Matching { binding, condition },
    ]
    | [
        PlayerSet::Matching { binding, condition },
        PlayerSet::OpponentsOf(PlayerRef::AbilityController),
    ]) = sets.as_slice()
    else {
        return false;
    };
    matches!(historical_damage_recipients(condition),
        Some(DamageRecipients::Players(PlayerSet::One(PlayerRef::Bound(player)))) if player.0 == binding.0)
}

fn historical_planeswalkers(objects: &ir::ObjectSet) -> bool {
    use ir::{
        DamageRecipients, EventZone, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet,
        ZoneScope,
    };
    let ObjectSet::Zone {
        filter: Filter::AllOf(filters),
        kind: ObjectKind::Permanent,
        scope: ZoneScope::Shared(EventZone::Battlefield),
    } = objects
    else {
        return false;
    };
    let ([
        Filter::CardType(CardType::Planeswalker),
        Filter::Condition(condition),
    ]
    | [
        Filter::Condition(condition),
        Filter::CardType(CardType::Planeswalker),
    ]) = filters.as_slice()
    else {
        return false;
    };
    matches!(
        historical_damage_recipients(condition),
        Some(DamageRecipients::Objects(Filter::SameObject(
            ObjectRef::Candidate
        )))
    )
}

fn historical_damage_recipients(condition: &ir::Condition) -> Option<&ir::DamageRecipients> {
    use ir::{
        Comparison, Condition, DamageEvent, DamageGrouping, DamageKind, DamageSubject, EventSpec,
        Expr, HistoryMeasure, HistoryWindow, NumberTest, ObjectFilter, ObjectKind, ObjectRef,
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                measure: HistoryMeasure::Occurrences,
                window: HistoryWindow::ThisGame,
            },
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let EventSpec::Damage(DamageEvent {
        sources: ObjectFilter::SameObject(ObjectRef::Source),
        source_kind: ObjectKind::Permanent,
        recipients,
        kind: DamageKind::Any,
        grouping: DamageGrouping::SourceRecipient,
        subject: DamageSubject::Recipient,
    }) = event.as_ref()
    else {
        return None;
    };
    Some(recipients)
}

pub(super) fn destruction_count_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EventZone, Expr, Instruction, ObjectFilter, ObjectSet, Operation, PlayerSet, Recipients,
    };
    let target = super::lone_target_slot(announcement)?;
    let ObjectFilter::Subtype(subtype) = &target.filter else {
        return None;
    };
    let subtype = super::mechanics::basic_land_label(subtype)?;
    if target.players.is_some()
        || target.kind != ir::TargetKind::Object(ir::ObjectDomain::permanent())
        || !matches!(target.count, ir::Count::Exactly(Expr::AnnouncedX))
    {
        return None;
    }
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::Destroy {
                    objects: ObjectSet::Targets(slot),
                    regeneration: true,
                },
        },
        Instruction::Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (Recipients::Union(recipients), Expr::CountObjects(counted)) = from_source(operation)?
    else {
        return None;
    };
    let ([
        Recipients::Objects(creatures),
        Recipients::Players(PlayerSet::All),
    ]
    | [
        Recipients::Players(PlayerSet::All),
        Recipients::Objects(creatures),
    ]) = recipients.as_slice()
    else {
        return None;
    };
    let ObjectSet::Matching { objects, filter } = counted.as_ref() else {
        return None;
    };
    let counted_subtype = match filter {
        ObjectFilter::Subtype(counted_subtype) => counted_subtype,
        ObjectFilter::AllOf(filters) => match filters.as_slice() {
            [
                ObjectFilter::Subtype(counted_subtype),
                ObjectFilter::OwnedBy(PlayerSet::All),
            ]
            | [
                ObjectFilter::OwnedBy(PlayerSet::All),
                ObjectFilter::Subtype(counted_subtype),
            ] => counted_subtype,
            _ => return None,
        },
        _ => return None,
    };
    if slot.0 != target.slot.0
        || super::mechanics::basic_land_label(counted_subtype)? != subtype
        || !creature_filter(creatures)?.is_empty()
        || !matches!(objects.as_ref(), ObjectSet::TransitionWhere {
            result: receipt,
            phase: ir::ObjectPhase::Before,
            from: Some(EventZone::Battlefield),
            to: Some(EventZone::Graveyard),
        } if receipt.0 == result.0)
    {
        return None;
    }
    Some(crate::compiler_damage::destruction_count_damage(subtype))
}

pub(super) fn activated(
    activation: ActivationSpec,
    additional_cost: Option<AdditionalCostSpec>,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let (effect, syntax, mechanic) = if let Some(effect) = source_counter_damage(operation) {
        (
            effect,
            "activated.source_counter_damage_to_creatures_and_players",
            "counter.source_count_mass_damage",
        )
    } else {
        // Loyalty and mana can each bind the announced amount. Keep fixed
        // loyalty costs closed to X, just like fixed mana costs.
        let admits_announced_x = activation.loyalty_cost
            == Some(vizier_content_magic::LoyaltyCost::RemoveChosenX)
            || activation
                .mana_cost
                .as_ref()
                .is_some_and(|mana| mana.symbols.contains(&crate::ManaSymbol::Variable));
        let (effect, opponents) = damage(operation, admits_announced_x)?;
        if opponents {
            (
                effect,
                "activated.each_opponent_damage",
                "damage.each_opponent_numeric",
            )
        } else {
            (
                effect,
                "activated.mass_damage",
                "damage.mass_numeric_selector",
            )
        }
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional_cost.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

pub(super) fn source_counter_damage(operation: &ir::Operation) -> Option<EffectSpec> {
    use ir::{ObjectRef, ObjectSet, PlayerSet, Recipients};
    let (
        Recipients::Union(groups),
        ir::Expr::CountCounters {
            recipients,
            kind: Some(kind),
            information: ir::Information::CurrentOrLastKnown,
        },
    ) = from_source(operation)?
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        Recipients::Objects(ObjectSet::One(ObjectRef::Source))
    ) {
        return None;
    }
    let ([
        Recipients::Objects(objects),
        Recipients::Players(PlayerSet::All),
    ]
    | [
        Recipients::Players(PlayerSet::All),
        Recipients::Objects(objects),
    ]) = groups.as_slice()
    else {
        return None;
    };
    if !creature_filter(objects)?.is_empty() {
        return None;
    }
    Some(EffectSpec::SetChangeBySourceCounters {
        counter: permanents::counter(kind)?,
        proposal: vizier_rules::ProposalKind::Damage,
        permanent_types: vec![PermanentType::Creature],
        players: true,
    })
}

pub(super) fn damage(
    operation: &ir::Operation,
    admits_announced_x: bool,
) -> Option<(EffectSpec, bool)> {
    use ir::{Expr, ObjectFilter, PlayerRef, PlayerSet, Recipients};
    let (recipients, expression) = from_source(operation)?;
    let amount = match expression {
        Expr::Constant(amount) if *amount > 0 => NumberExpr::Constant(*amount),
        Expr::AnnouncedX if admits_announced_x => NumberExpr::Variable(NumberVariable::ChosenX),
        _ => return None,
    };
    let (objects, players) = match recipients {
        Recipients::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
            if matches!(amount, NumberExpr::Constant(_)) =>
        {
            return Some((EffectSpec::OpponentDamage { amount }, true));
        }
        Recipients::Objects(objects) => (objects, false),
        Recipients::Union(groups) => match groups.as_slice() {
            [
                Recipients::Objects(objects),
                Recipients::Players(PlayerSet::All),
            ]
            | [
                Recipients::Players(PlayerSet::All),
                Recipients::Objects(objects),
            ] => (objects, true),
            _ => return None,
        },
        _ => return None,
    };
    let mut attacking = false;
    let mut exclude_source = false;
    let mut keyword = None;
    let mut required_subtypes = Vec::new();
    let mut excluded_subtypes = Vec::new();
    for qualifier in creature_filter(objects)? {
        match qualifier {
            ObjectFilter::Attacking if !players && !attacking => attacking = true,
            ObjectFilter::Subtype(kind)
                if !players && required_subtypes.is_empty() && excluded_subtypes.is_empty() =>
            {
                required_subtypes.push(tokens::creature_subtype(kind)?.to_owned());
            }
            ObjectFilter::HasKeyword(required)
                if keyword.is_none()
                    && required_subtypes.is_empty()
                    && excluded_subtypes.is_empty() =>
            {
                keyword = Some(KeywordConstraint::Required(granted_flag(required)?));
            }
            ObjectFilter::Not(excluded) => match excluded.as_ref() {
                ObjectFilter::SameObject(ir::ObjectRef::Source) if !exclude_source => {
                    exclude_source = true;
                }
                ObjectFilter::Subtype(kind)
                    if !players && required_subtypes.is_empty() && excluded_subtypes.is_empty() =>
                {
                    excluded_subtypes.push(tokens::creature_subtype(kind)?.to_owned());
                }
                ObjectFilter::HasKeyword(excluded)
                    if keyword.is_none()
                        && required_subtypes.is_empty()
                        && excluded_subtypes.is_empty() =>
                {
                    keyword = Some(KeywordConstraint::Excluded(granted_flag(excluded)?));
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    if (!required_subtypes.is_empty() || !excluded_subtypes.is_empty())
        && (attacking || keyword.is_some())
    {
        return None;
    }
    Some((
        EffectSpec::Primitive(EffectPrimitive::MassDamage {
            opponents_only: false,
            exclude_source,
            amount,
            permanent_types: vec![PermanentType::Creature],
            required_subtypes,
            excluded_subtypes,
            keyword,
            attacking,
            players,
        }),
        false,
    ))
}

pub(super) fn controlled_entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source: super::Source<'_>,
) -> Option<Lowered> {
    let (exclude_source, qualifiers) = super::entry_matching::controlled_entry_qualifiers(event)?;
    let filter = super::counters::controlled_entry_filter(qualifiers)?;
    let mechanic = match source.label {
        None => "damage.controlled_entry_each_opponent",
        Some("Landfall")
            if !exclude_source
                && matches!(
                    &filter, TargetSpecPredicate::PermanentTypes(types) if types == &[PermanentType::Land]
                ) =>
        {
            "damage.landfall_each_opponent"
        }
        _ => return None,
    };
    let (effect @ EffectSpec::OpponentDamage { .. }, _) = damage(operation, false)? else {
        return None;
    };
    let mut ability =
        crate::compiler_triggers::source_entry_trigger_ast(None, Some(filter), vec![effect]);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ability else {
        return None;
    };
    trigger.subject = TriggerSubject::Any;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.exclude_source = exclude_source;
    Some((
        ability,
        "trigger.controlled_entry_each_opponent_damage",
        mechanic,
    ))
}

pub(super) fn entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet, Recipients};
    if !is_source_entry(event) {
        return None;
    }
    let (recipients, ir::Expr::Constant(amount)) = from_source(operation)? else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    let (effect, syntax, mechanic) = match recipients {
        Recipients::Players(PlayerSet::OpponentsOf(PlayerRef::AbilityController)) => (
            EffectSpec::OpponentDamage {
                amount: NumberExpr::Constant(*amount),
            },
            "trigger.source_enters_each_opponent_damage",
            "trigger.source_entry_each_opponent_damage",
        ),
        Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)) => (
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount: *amount,
                },
            },
            "trigger.source_enters_controller_damage",
            "trigger.source_entry_controller_damage",
        ),
        Recipients::Objects(objects)
            if matches!(creature_filter(objects)?.as_slice(), [ObjectFilter::Not(excluded)]
                if matches!(excluded.as_ref(), ObjectFilter::SameObject(ir::ObjectRef::Source)))
                && *amount <= i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) =>
        {
            return Some((
                crate::compiler_triggers::source_entry_trigger_ast(
                    None,
                    None,
                    vec![EffectSpec::Primitive(EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(*amount),
                        recipient: EffectRecipient::OtherCreatures,
                    })],
                ),
                "trigger.source_enters_other_creature_damage",
                "trigger.source_entry_other_creature_damage",
            ));
        }
        _ => return None,
    };
    Some((
        trigger_ast(
            crate::compiler_triggers::entry_damage::entry_trigger(Some(source_type?)),
            vec![effect],
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn source_zone_change(
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let (from, to) = super::trigger_alternatives::SourceEvent::classify(event)?.zones()?;
    Some(source_zone_damage(from, to, zone_damage_effect(operation)?))
}

fn zone_damage_effect(operation: &ir::Operation) -> Option<EffectSpec> {
    let (effect, false) = damage(operation, false)? else {
        return None;
    };
    matches!(
        effect,
        EffectSpec::Primitive(
            EffectPrimitive::MassDamage {
                keyword: Some(_),
                ..
            } | EffectPrimitive::MassDamage {
                exclude_source: true,
                ..
            }
        )
    )
    .then_some(effect)
}

fn source_zone_damage(
    from: Option<AbilityZone>,
    to: Option<AbilityZone>,
    effect: EffectSpec,
) -> Lowered {
    let ability = match (from, to) {
        (None, Some(AbilityZone::Battlefield)) => {
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect])
        }
        (Some(AbilityZone::Battlefield), Some(AbilityZone::Graveyard)) => {
            crate::compiler_triggers::source_death_trigger_ast(effect)
        }
        _ => crate::compiler_triggers::source_zone_change_effect_ast(from, to, effect),
    };
    (
        ability,
        "trigger.source_zone_change_mass_damage",
        "damage.source_zone_change_mass",
    )
}

fn creature_filter(objects: &ir::ObjectSet) -> Option<Vec<&ir::ObjectFilter>> {
    use ir::ObjectFilter::{AllOf, CardType as Type};
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects
    else {
        return None;
    };
    if matches!(filter, Type(CardType::Creature)) {
        return Some(Vec::new());
    }
    let AllOf(filters) = filter else {
        return None;
    };
    filters
        .iter()
        .any(|filter| matches!(filter, Type(CardType::Creature)))
        .then(|| {
            filters
                .iter()
                .filter(|filter| !matches!(filter, Type(CardType::Creature)))
                .collect()
        })
}

/// A fixed, source-dealt effect at its controller's end step, independent of
/// the source's card type and of Room unlock events.
pub(super) fn controller_end_step_damage(ability: &ir::Ability) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                point: ir::TurnPoint::EndStepBegins,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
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
    super::unannounced(announcement).then_some(())?;
    let (effect, opponents) = damage(super::single_operation(body)?, false)?;
    opponents.then_some(())?;
    let trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::End,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    Some((
        crate::ability_spec::trigger_ast(trigger, vec![effect]),
        "trigger.controller_end_step_each_opponent_damage",
        "trigger.controller_end_step_each_opponent_damage",
    ))
}
