//! Activated effects that capture a source or target incarnation through a zone change.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    AbilityZone, DelayedObjectEvent, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    NumberExpr, PermanentType, TargetSpecPredicate,
    ability_spec::{activated_effects, one},
};

use super::super::{
    Lowered, activation, first_target, single_announced_target, single_operation, target_domain,
    unannounced,
};

pub(super) fn mutual_sacrifice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EffectSubjects, Expr::Constant, Instruction::Effect, ObjectFilter as Filter, ObjectRef,
        Operation, PlayerRef::AbilityController, PlayerSet::One,
    };

    let target = super::super::single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(One(AbilityController)),
        Filter::Property {
            property: ir::Property::Toughness,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: Constant(maximum),
                },
        },
    ] = filters.as_slice()
    else {
        return None;
    };
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(objects),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
        Effect {
            operation: source_leaves,
            ..
        },
        Effect {
            operation: target_leaves,
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Change::Pump {
            power: Constant(power),
            toughness: Constant(toughness),
        },
        ir::Change::GrantKeyword(keyword),
    ] = changes.as_slice()
    else {
        return None;
    };
    if !first_target(objects)
        || !sacrifices_other_on_departure(source_leaves, EffectRecipient::Source)
        || !sacrifices_other_on_departure(target_leaves, EffectRecipient::Target)
    {
        return None;
    }
    Some(
        crate::compiler_delayed_keyword::target_pump_keyword_and_mutual_sacrifice(
            activation::fixed_activation(cost, limits)?,
            TargetSpecPredicate::CreatureToughnessAtMost {
                maximum: *maximum,
                controller: crate::TargetSpecControllerRelation::SourceController,
            },
            *power,
            *toughness,
            super::super::super::keywords::granted_flag(keyword)?,
        ),
    )
}

fn sacrifices_other_on_departure(operation: &ir::Operation, subject: EffectRecipient) -> bool {
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::EndOfTurn,
        announcement,
        body,
        once: false,
        intervening_if: None,
    } = operation
    else {
        return false;
    };
    if !unannounced(announcement) || departure(event) != Some((subject, AbilityZone::Any)) {
        return false;
    }
    let Some(ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects,
        choose: None,
    }) = single_operation(body)
    else {
        return false;
    };
    match subject {
        EffectRecipient::Source => first_target(objects),
        EffectRecipient::Target => matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)),
        _ => false,
    }
}

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    immediate: &ir::Operation,
    delayed: &ir::Operation,
) -> Option<Lowered> {
    let target = single_announced_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(
        target.filter,
        ir::ObjectFilter::CardType(CardType::Creature)
    ) {
        return None;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation,
    } = immediate
    else {
        return None;
    };
    if !first_target(objects) {
        return None;
    }
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::EndOfTurn,
        announcement: delayed_announcement,
        body,
        once: false,
        intervening_if: None,
    } = delayed
    else {
        return None;
    };
    // The observed incarnation can depart the battlefield at most once.
    if !unannounced(delayed_announcement) {
        return None;
    }
    let (subject, to_zone) = departure(event)?;
    let operation = single_operation(body)?;
    if matches!(evaluation, ir::EffectEvaluation::LiveObjects)
        && subject == EffectRecipient::Target
        && to_zone == AbilityZone::Graveyard
        && protects_and_exiles(changes, operation)
    {
        return Some(crate::compiler_activated::damage_protection_and_exile(
            activation::fixed_activation(cost, limits)?,
            super::super::creature_target(),
        ));
    }
    if !matches!(evaluation, ir::EffectEvaluation::Snapshot) {
        return None;
    }
    let (immediate, delayed, syntax, mechanic) = effects(changes, operation, subject, to_zone)?;
    Some((
        activated_effects(
            activation::fixed_activation(cost, limits)?,
            vec![one(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))],
            vec![
                immediate,
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: DelayedObjectEvent::ZoneChange {
                        from_zone: AbilityZone::Battlefield,
                        to_zone,
                    },
                    subject,
                    effect: Box::new(delayed),
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        syntax,
        mechanic,
    ))
}

fn protects_and_exiles(changes: &[ir::Change], operation: &ir::Operation) -> bool {
    use ir::{Change::Rule, RuleChange};
    matches!(
        changes,
        [
            Rule(RuleChange::Prohibit(ir::ObjectAction::Regenerate)),
            Rule(RuleChange::Unique(
                ir::UniqueObjectRule::DamageToItUnpreventable
            )),
        ]
    ) && matches!(operation, ir::Operation::Move {
        objects: ir::ObjectSet::One(ir::ObjectRef::EventDestination),
        destination: ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp, arrival,
        },
        qualifiers,
    } if arrival.counters.is_empty() && arrival.states.is_empty() && qualifiers.is_empty())
}

fn departure(event: &ir::EventSpec) -> Option<(EffectRecipient, AbilityZone)> {
    let (objects, zone) = match event {
        ir::EventSpec::Object {
            event: ir::ObjectEvent::LeavesBattlefield,
            objects,
        } => (objects, AbilityZone::Any),
        ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects,
        } => (objects, AbilityZone::Graveyard),
        _ => return None,
    };
    let recipient = match objects {
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source) => EffectRecipient::Source,
        ir::ObjectFilter::SameObject(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        }) => EffectRecipient::Target,
        _ => return None,
    };
    Some((recipient, zone))
}

fn effects(
    changes: &[ir::Change],
    operation: &ir::Operation,
    subject: EffectRecipient,
    zone: AbilityZone,
) -> Option<(EffectSpec, EffectSpec, &'static str, &'static str)> {
    match (changes, operation, subject, zone) {
        (
            [
                ir::Change::Pump {
                    power: ir::Expr::Constant(power),
                    toughness: ir::Expr::Constant(toughness),
                },
            ],
            ir::Operation::Sacrifice {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            },
            EffectRecipient::Target,
            AbilityZone::Any,
        ) => Some((
            EffectSpec::Pump {
                power: NumberExpr::Constant(*power),
                toughness: NumberExpr::Constant(*toughness),
                recipient: EffectRecipient::Target,
            },
            EffectSpec::SacrificeBoundObject,
            "activated.target_pump_and_sacrifice_source_when_target_leaves",
            "continuous.target_pump_and_delayed_source_sacrifice",
        )),
        (
            [ir::Change::GrantKeyword(ir::Keyword::Landwalk(filter))],
            ir::Operation::Destroy {
                objects,
                regeneration,
            },
            subject,
            zone,
        ) if matches!(filter.as_ref(), ir::ObjectFilter::Subtype(SubType::Island)) => {
            let (recipient, syntax, mechanic) = match (subject, zone, regeneration) {
                (EffectRecipient::Target, AbilityZone::Graveyard, true)
                    if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) =>
                {
                    (
                        EffectRecipient::Source,
                        "activated.grant_keyword_and_destroy_source_when_target_dies",
                        "continuous.grant_keyword_and_delayed_source_destroy_on_target_death",
                    )
                }
                (EffectRecipient::Source, AbilityZone::Any, false) if first_target(objects) => (
                    EffectRecipient::Target,
                    "activated.grant_keyword_and_destroy_target_when_source_leaves",
                    "continuous.grant_keyword_and_delayed_target_destroy_on_source_leaves",
                ),
                _ => return None,
            };
            Some((
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Islandwalk,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::DestroyObject {
                    recipient,
                    regeneration_allowed: *regeneration,
                },
                syntax,
                mechanic,
            ))
        }
        _ => None,
    }
}
