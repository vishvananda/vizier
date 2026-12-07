//! Triggers that bind a choice or a keyword action to their typed event.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{
    AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, GrantedKeyword, NumberExpr,
    SourceTapCondition, TriggerControllerScope, TriggerPlayer, TriggerStep, TriggerSubject,
    ability_spec::{self, ResolutionPermanentSelectionSpec},
};

use super::super::{
    Lowered, Source, actions, casting, color, is_source_entry, single_operation, single_target,
    spell_program, target_move, unannounced, zone_triggers,
};
use PlayerRef::{AbilityController, EventSubject};
use ir::{
    EventSpec, EventZone, Expr, Instruction::Effect, ObjectEvent, ObjectFilter as Filter,
    ObjectKind, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet, TargetSlot, TurnPoint,
    ZoneScope,
};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    if unannounced(announcement) {
        if let Some(lowered) = upkeep_pay_and_tap(event, body) {
            return Some(lowered);
        }
        let operation = single_operation(body)?;
        return scry(event, operation, source).or_else(|| ferocious_attack(event, operation));
    }
    if is_source_entry(event)
        && let Some(target) = actions::airbend_target(announcement, body)
    {
        let mut trigger = crate::compiler_earthbend::zone_trigger();
        trigger.to_zone = Some(AbilityZone::Battlefield);
        return Some(crate::compiler_airbend::source_entry(trigger, vec![target]));
    }
    if source_attacks(event)
        && let Operation::SetTapped {
            objects,
            tapped: true,
        } = single_operation(body)?
        && super::super::first_target(objects)
    {
        let target = single_target(announcement)?;
        if !super::super::target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield) {
            return None;
        }
        let predicate = super::super::entry_target::opponent_permanent(&target.filter)?;
        let (mut ast, _, _) = crate::compiler_goad::source_attacks_goad(predicate);
        let crate::AbilityAst::TriggeredEffects { effects, .. } = &mut ast else {
            return None;
        };
        *effects = vec![EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::Target,
        }];
        return Some((
            ast,
            "trigger.source_attacks_tap_target",
            "trigger.source_attacks_tap_target",
        ));
    }
    let Operation::Keyword {
        actor: PlayerSet::One(AbilityController),
        action,
    } = single_operation(body)?
    else {
        return None;
    };
    match action {
        ir::KeywordAction::Earthbend {
            amount: Expr::Constant(amount),
            object:
                ObjectRef::Target {
                    slot: TargetSlot(0),
                    index: 0,
                },
        } => earthbend(
            event,
            single_target(announcement)?,
            u16::try_from(*amount).ok()?,
            reminder,
        ),
        ir::KeywordAction::Goad {
            object:
                ObjectRef::Target {
                    slot: TargetSlot(0),
                    index: 0,
                },
        } if source_attacks(event) => {
            let target = spell_program::creature_filter(single_target(announcement)?)?;
            Some(crate::compiler_goad::source_attacks_goad(target))
        }
        _ => None,
    }
}

fn upkeep_pay_and_tap(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: PlayerSet::All
        }
    ) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::ChooseAndPay {
                    actor: PlayerSet::One(EventSubject),
                    objects:
                        ObjectSet::Zone {
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::AllOf(filters),
                        },
                    cost,
                },
            ..
        },
        Effect {
            operation:
                Operation::SetTapped {
                    objects:
                        ObjectSet::Zone {
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            kind: ObjectKind::Permanent,
                            filter: Filter::InSet(chosen),
                        },
                    tapped,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        chosen.as_ref(),
        ObjectSet::Earlier {
            what: ir::EarlierObjects::Selected,
            by: None
        }
    ) {
        return None;
    }
    let mut selection = ResolutionPermanentSelectionSpec {
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        color: None,
        tapped: None,
        excluded_keywords: Vec::new(),
        controller: None,
        creator: None,
    };
    for filter in filters {
        match filter {
            Filter::CardType(kind) if selection.permanent_types.is_empty() => {
                selection
                    .permanent_types
                    .push(target_move::permanent_type(kind)?);
            }
            Filter::Color(value) if selection.color.is_none() => {
                selection.color = Some(color(value)?);
            }
            Filter::Tapped if selection.tapped.is_none() => selection.tapped = Some(true),
            Filter::ControlledBy(PlayerSet::One(EventSubject))
                if selection.controller.is_none() =>
            {
                selection.controller = Some(TriggerPlayer::ActivePlayer);
            }
            Filter::Not(value)
                if selection.excluded_keywords.is_empty()
                    && matches!(value.as_ref(), Filter::HasKeyword(ir::Keyword::Flying)) =>
            {
                selection.excluded_keywords.push(GrantedKeyword::Flying);
            }
            _ => return None,
        }
    }
    if selection.permanent_types.is_empty() || selection.controller.is_none() {
        return None;
    }
    Some(
        crate::compiler_resolution_selection::upkeep_select_pay_and_tap(
            casting::parsed_mana_cost(cost)?,
            selection,
            *tapped,
        ),
    )
}

fn earthbend(
    event: &EventSpec,
    target: &ir::TargetSpec,
    amount: u16,
    reminder: bool,
) -> Option<Lowered> {
    if !super::super::animations::earthbend_target(target) {
        return None;
    }
    let mut trigger = crate::compiler_earthbend::zone_trigger();
    if zone_triggers::is_source_death(event) {
        trigger.from_zone = Some(AbilityZone::Battlefield);
        trigger.to_zone = Some(AbilityZone::Graveyard);
    } else if is_source_entry(event) {
        trigger.to_zone = Some(AbilityZone::Battlefield);
    } else {
        let EventSpec::Player {
            event: ir::PlayerEvent::EntersUnderControl,
            players: PlayerSet::All,
            objects: Some(Filter::AllOf(filters)),
        } = event
        else {
            return None;
        };
        let other = |filter: &Filter| {
            matches!(filter, Filter::Not(value)
            if matches!(value.as_ref(), Filter::SameObject(ObjectRef::Source)))
        };
        if filters.len() != 3
            || !filters.iter().any(other)
            || !filters
                .iter()
                .any(|filter| matches!(filter, Filter::Subtype(SubType::Ally)))
            || !filters.iter().any(|filter| {
                matches!(
                    filter,
                    Filter::ControlledBy(PlayerSet::One(AbilityController))
                )
            })
        {
            return None;
        }
        trigger.to_zone = Some(AbilityZone::Battlefield);
        trigger.subject = TriggerSubject::Any;
        trigger.controller_scope = TriggerControllerScope::SourceController;
        trigger.exclude_source = true;
        trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentSubtype(
            "Ally".to_owned(),
        ));
    }
    let (ast, syntax, mechanic) = crate::compiler_earthbend::trigger_with_effects(
        trigger,
        vec![EffectSpec::Earthbend {
            amount,
            return_ability_ordinal: 0,
        }],
    );
    Some((
        ast,
        syntax,
        if reminder {
            "earthbend.reminder"
        } else {
            mechanic
        },
    ))
}

fn scry(event: &EventSpec, operation: &Operation, source: Source<'_>) -> Option<Lowered> {
    let Operation::Scry {
        players: PlayerSet::One(AbilityController),
        amount: Expr::Constant(amount),
    } = operation
    else {
        return None;
    };
    let effect = crate::compiler_ordered_zones::scry_effect(spell_program::bounded_count(*amount)?);
    match event {
        EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: PlayerSet::One(AbilityController),
            spells: Filter::TargetsAny(recipients),
        } if matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source))
        ) =>
        {
            Some(crate::compiler_triggers::heroic::trigger(
                vec![effect],
                source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Heroic — ")),
            ))
        }
        EventSpec::Turn {
            point: TurnPoint::EndStepBegins,
            players: PlayerSet::One(AbilityController),
        } => Some((
            ability_spec::step_trigger_ast(
                TriggerStep::End,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
                effect,
            ),
            "trigger.end_step_scry",
            "object.scry",
        )),
        _ => None,
    }
}

fn ferocious_attack(event: &EventSpec, operation: &Operation) -> Option<Lowered> {
    let EventSpec::Filtered { event, condition } = event else {
        return None;
    };
    if !source_attacks(event) {
        return None;
    }
    let Some((AbilityController, Filter::AllOf(filters), 1)) = control_count(condition) else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), power]
    | [power, Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    let Filter::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: Expr::Constant(power),
            },
    } = power
    else {
        return None;
    };
    let Operation::GainLife {
        players: PlayerSet::One(AbilityController),
        amount: Expr::Constant(life),
    } = operation
    else {
        return None;
    };
    (*life > 0).then(|| {
        crate::compiler_ferocious::observed_attack(
            *power,
            vec![EffectSpec::Primitive(EffectPrimitive::LifeGain {
                recipient: EffectRecipient::AbilityController,
                amount: NumberExpr::Constant(*life),
            })],
        )
    })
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
