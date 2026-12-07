//! Bind independent object operations in spell, activation and trigger bodies.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    AbilityAst, AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec, TargetCountBinding,
    TargetSpecPredicate, TriggerObservationCondition,
    ability_spec::{one, spell_effects, trigger_ast_with_targets},
};

use super::{
    Lowered, activation, activation_costs, counters, entry_target, observed_pump, player_events,
    spell_program, target_move,
};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if single_support(announcement, body) {
        return None;
    }
    let (targets, effects) = body_effects(announcement, body, AbilityKind::Activated, false)?;
    let (activation, additional) =
        if targets.is_empty() || effects.iter().any(EffectSpec::uses_announced_target_set) {
            activation::fixed_cost(cost, limits).or_else(|| {
                activation_costs::fixed_permanent_sacrifice(cost, limits)
                    .map(|(activation, payment)| (activation, Some(payment)))
            })?
        } else {
            (activation::fixed_activation(cost, limits)?, None)
        };
    Some(activation_effects(activation, additional, targets, effects))
}

pub(super) fn scoped_activation(
    activation: crate::ActivationSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (targets, effects) = body_effects(announcement, body, AbilityKind::Activated, false)?;
    if targets.is_empty()
        || !effects
            .iter()
            .all(|effect| uses_target(effect) || controller_effect(effect))
    {
        return None;
    }
    Some(activation_effects(activation, None, targets, effects))
}

fn activation_effects(
    activation: crate::ActivationSpec,
    additional_cost: Option<crate::AdditionalCostSpec>,
    targets: Vec<crate::TargetSpec>,
    effects: Vec<EffectSpec>,
) -> Lowered {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional_cost.into_iter().collect(),
            targets,
            mode_choice: None,
            effects,
            duration: None,
        },
        "activated.ordered_object_effects",
        "activated.ordered_object_effects",
    )
}

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let (targets, effects) = body_effects(announcement, body, AbilityKind::Spell, false)?;
    if targets.is_empty()
        || !effects
            .iter()
            .all(|effect| uses_target(effect) || controller_effect(effect))
    {
        return None;
    }
    Some((
        spell_effects(targets, effects, None),
        "spell.ordered_object_effects",
        "spell.ordered_object_effects",
    ))
}

pub(super) fn tap_spell(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let ir::Operation::SetTapped { objects, tapped } = operation else {
        return None;
    };
    (recipient(objects)? == EffectRecipient::AnnouncedTargets).then_some(())?;
    let target = super::lone_target_slot(announcement).filter(|target| target.players.is_none())?;
    let predicate = permanent_target(target, false)?;
    let target_spec = bounded_group(&target.count, AbilityKind::Spell, predicate)?;
    let (syntax, mechanic) = if target_spec.count_binding == TargetCountBinding::ExactlyChosenX {
        ("spell.set_tapped_chosen_x", "permanent.set_tapped")
    } else if *tapped
        && target_spec.minimum == 0
        && target_spec.maximum == 2
        && super::creature_permanent(target)
    {
        ("spell.set_tapped_up_to_two", "permanent.set_tapped")
    } else {
        (
            "spell.ordered_object_effects",
            "spell.ordered_object_effects",
        )
    };
    Some((
        spell_effects(
            vec![target_spec],
            vec![EffectSpec::SetTapped {
                tapped: *tapped,
                recipient: EffectRecipient::AnnouncedTargets,
            }],
            None,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn source_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::is_source_entry(event) || single_support(announcement, body) {
        return None;
    }
    let (targets, effects) = body_effects(announcement, body, AbilityKind::Triggered, false)?;
    let mut ast = crate::compiler_triggers::source_entry_trigger_ast(None, None, effects);
    let AbilityAst::TriggeredEffects {
        targets: binding, ..
    } = &mut ast
    else {
        return None;
    };
    *binding = targets;
    Some((
        ast,
        "trigger.entry_ordered_object_effects",
        "trigger.entry_ordered_object_effects",
    ))
}

pub(super) fn source_attack(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let saddled = observed_pump::saddled_attack(event);
    if !saddled && !super::is_source_attack(event) {
        return None;
    }
    let (targets, effects) = body_effects(announcement, body, AbilityKind::Triggered, true)?;
    let mut trigger = crate::compiler_triggers::source_attack_draw::source_attack_trigger();
    trigger.observation_condition = saddled.then_some(TriggerObservationCondition::SourceSaddled);
    Some((
        trigger_ast_with_targets(trigger, targets, effects),
        "trigger.attack_ordered_object_effects",
        "trigger.attack_ordered_object_effects",
    ))
}

// These contexts also admit the keyword action, which has its own presentation.
fn single_support(announcement: &ir::Announcement, body: &ir::Program) -> bool {
    super::single_operation(body)
        .and_then(|operation| counters::support_amount(announcement, operation, true))
        .is_some()
}

fn body_effects(
    announcement: &ir::Announcement,
    body: &ir::Program,
    kind: AbilityKind,
    attack: bool,
) -> Option<(Vec<crate::TargetSpec>, Vec<EffectSpec>)> {
    let effects = body
        .instructions
        .iter()
        .map(lower_instruction)
        .collect::<Option<Vec<_>>>()?;
    let bounded = effects.iter().any(EffectSpec::uses_announced_target_set);
    if bounded {
        if !effects
            .iter()
            .all(|effect| effect.uses_announced_target_set() || controller_effect(effect))
        {
            return None;
        }
    } else if effects.len() < 2 || effects.iter().any(controller_effect) {
        return None;
    }
    let targets = if effects.iter().any(uses_target) {
        let target = if bounded {
            super::lone_target_slot(announcement).filter(|target| target.players.is_none())?
        } else {
            super::single_target(announcement)?
        };
        let predicate = permanent_target(target, attack)?;
        let specification = if bounded {
            bounded_group(&target.count, kind, predicate)?
        } else {
            one(predicate)
        };
        vec![specification]
    } else {
        super::unannounced(announcement).then_some(())?;
        Vec::new()
    };
    Some((targets, effects))
}

pub(super) fn bounded_group(
    count: &ir::Count,
    kind: AbilityKind,
    predicate: TargetSpecPredicate,
) -> Option<crate::TargetSpec> {
    use ir::{Count, Expr, Information, ObjectRef, ObjectSet, PlayerRef, PlayerSet, Recipients};

    match count {
        Count::Exactly(Expr::AnnouncedX) if kind == AbilityKind::Spell => {
            Some(crate::ability_spec::chosen_x(predicate))
        }
        Count::PerPlayer {
            players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            each,
        } if matches!(each.as_ref(), Count::UpTo(Expr::Constant(1))) => {
            let mut target = one(predicate);
            target.minimum = 0;
            target.chooser = crate::TargetChooser::AbilityControllerForEachOpponent;
            Some(target)
        }
        Count::UpTo(Expr::CountCounters {
            recipients,
            kind: Some(counter),
            information: Information::CurrentOrLastKnown,
        }) if kind == AbilityKind::Activated
            && matches!(
                recipients.as_ref(),
                Recipients::Objects(ObjectSet::One(ObjectRef::Source))
            ) =>
        {
            let mut target = one(predicate);
            target.minimum = 0;
            target.maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
            target.count_binding =
                TargetCountBinding::UpToSourceCounters(super::permanents::counter(counter)?);
            Some(target)
        }
        _ => {
            let mut target = one(predicate);
            (target.minimum, target.maximum) = count_bounds(count)?;
            Some(target)
        }
    }
}

pub(super) fn permanent_target(
    target: &ir::TargetSpec,
    attack: bool,
) -> Option<TargetSpecPredicate> {
    super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    )
    .then_some(())?;
    attack
        .then(|| defending_creature(target))
        .flatten()
        .or_else(|| entry_target::opponent_permanent(&target.filter))
        .or_else(|| target_move::destruction_filter(&target.filter))
        .or_else(|| counters::target_filter(target))
        .or_else(|| mixed_types_or_subtypes(&target.filter))
}

fn count_bounds(count: &ir::Count) -> Option<(u16, u16)> {
    use ir::{Count, Expr::Constant};
    let (minimum, maximum) = match count {
        Count::Exactly(Constant(count)) => (*count, *count),
        Count::UpTo(Constant(maximum)) => (0, *maximum),
        Count::Between {
            minimum: Constant(minimum),
            maximum: Constant(maximum),
        } => (*minimum, *maximum),
        _ => return None,
    };
    let maximum = spell_program::bounded_count(maximum)?;
    let minimum = u16::try_from(minimum).ok()?;
    (minimum <= maximum).then_some((minimum, maximum))
}

fn defending_creature(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::{
        ObjectFilter::{CardType as Type, ControlledBy},
        ObjectRef, PlayerRef, PlayerSet,
    };

    let ir::ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    (matches!(filters.as_slice(),
        [Type(CardType::Creature), ControlledBy(PlayerSet::One(PlayerRef::DefendingPlayerOf(source)))]
        | [ControlledBy(PlayerSet::One(PlayerRef::DefendingPlayerOf(source))), Type(CardType::Creature)]
        if matches!(source.as_ref(), ObjectRef::Source)
    )).then_some(TargetSpecPredicate::DefendingPlayerCreature)
}

fn mixed_types_or_subtypes(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    let ir::ObjectFilter::AnyOf(alternatives) = filter else {
        return None;
    };
    let mut card_types = Vec::new();
    let mut subtypes = Vec::new();
    for filter in alternatives {
        match filter {
            ir::ObjectFilter::CardType(kind) => card_types.push(target_move::permanent_type(kind)?),
            ir::ObjectFilter::Subtype(subtype) => {
                subtypes.push(target_move::permanent_subtype(subtype)?);
            }
            _ => return None,
        }
    }
    if card_types.is_empty() || subtypes.is_empty() {
        return None;
    }
    Some(TargetSpecPredicate::PermanentTypesOrSubtypes {
        card_types,
        subtypes,
    })
}

fn uses_target(effect: &EffectSpec) -> bool {
    effect.uses_announced_target_set()
        || matches!(
            effect,
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                ..
            } | EffectSpec::SetTapped {
                recipient: EffectRecipient::Target,
                ..
            } | EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                recipient: EffectRecipient::Target,
                ..
            })
        )
}

fn controller_effect(effect: &EffectSpec) -> bool {
    matches!(
        effect,
        EffectSpec::Primitive(
            EffectPrimitive::Draw {
                recipient: EffectRecipient::AbilityController,
                ..
            } | EffectPrimitive::LifeGain {
                recipient: EffectRecipient::AbilityController,
                ..
            }
        ) | EffectSpec::LoseLife {
            recipient: EffectRecipient::AbilityController,
            ..
        }
    )
}

fn recipient(objects: &ir::ObjectSet) -> Option<EffectRecipient> {
    if target_move::first_target(objects) {
        Some(EffectRecipient::Target)
    } else if matches!(objects, ir::ObjectSet::Targets(ir::TargetSlot(0))) {
        Some(EffectRecipient::AnnouncedTargets)
    } else if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        Some(EffectRecipient::Source)
    } else {
        None
    }
}

fn lower_instruction(instruction: &ir::Instruction) -> Option<EffectSpec> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    match operation {
        ir::Operation::Destroy {
            objects,
            regeneration,
        } => {
            let recipient = recipient(objects)?;
            matches!(
                recipient,
                EffectRecipient::Target | EffectRecipient::AnnouncedTargets
            )
            .then_some(EffectSpec::DestroyObject {
                recipient,
                regeneration_allowed: *regeneration,
            })
        }
        ir::Operation::SetTapped { objects, tapped } => Some(EffectSpec::SetTapped {
            tapped: *tapped,
            recipient: recipient(objects)?,
        }),
        ir::Operation::PutCounters { .. } => {
            let (objects, kind, amount) = counters::placement(operation)?;
            match recipient(objects)? {
                EffectRecipient::Source => Some(counters::source_change(kind, amount)),
                recipient @ (EffectRecipient::Target | EffectRecipient::AnnouncedTargets) => {
                    Some(counters::effect(kind, amount, recipient))
                }
                _ => None,
            }
        }
        ir::Operation::Draw { .. }
        | ir::Operation::GainLife { .. }
        | ir::Operation::LoseLife { .. } => {
            player_events::fixed_effect(operation, EffectRecipient::AbilityController)
        }
        _ => None,
    }
}
