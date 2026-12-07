//! Keep payment receipts tied to the independently announced follow-up.
use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec, PermanentType,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject, ability_spec, compiler_collect_evidence::ReflexiveSpec,
};

use super::{
    Lowered, Source, is_source_entry, optional_triggers::controller_optional, single_operation,
};
use ir::{
    EventSpec, Expr::Constant, Instruction::Effect, ObjectRef, ObjectSet, Operation,
    PlayerRef::AbilityController, PlayerSet::One,
};

pub(super) fn lower(event: &EventSpec, body: &ir::Program, source: Source<'_>) -> Option<Lowered> {
    if matches!(
        event,
        EventSpec::Player {
            event: ir::PlayerEvent::CollectsEvidence,
            players: One(AbilityController),
            objects: None,
        }
    ) {
        return evidence_collected(body, source);
    }
    if is_source_entry(event)
        && let Some(energy) = energy_damage(body)
    {
        return Some(energy);
    }
    let instructions = controller_optional(body)?.instructions.as_slice();
    fixed_mana_payment(event, instructions).or_else(|| evidence(event, instructions))
}

fn energy_damage(body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr, ObjectFilter as Filter, PaidResource, Recipients};
    use oracle_ir_grammar::model::mtg_types::CardType;

    let [
        Effect {
            operation:
                Operation::Keyword {
                    actor: One(AbilityController),
                    action:
                        ir::KeywordAction::GainEnergy {
                            amount: Constant(gain),
                        },
                },
            ..
        },
        Effect {
            operation:
                Operation::PayAnyAmount {
                    actor: One(AbilityController),
                    resource: PaidResource::Energy,
                },
            result: payment,
        },
        Effect {
            operation:
                Operation::ReflexiveTrigger {
                    performed: Some(cause),
                    condition: None,
                    announcement,
                    body: payoff,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if payment.0 != cause.0 || *gain <= 0 || !super::unannounced(announcement) {
        return None;
    }
    let Operation::DealDamage {
        source: ObjectRef::Source,
        amount: Expr::Performed(paid),
        preventable: true,
        recipients:
            Recipients::Objects(ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: Filter::AllOf(filters),
            }),
        rider: None,
        additional: additional_damage,
    } = single_operation(payoff)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if paid.0 != payment.0
        || !matches!(filters.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::Not(source)]
                if matches!(source.as_ref(), Filter::SameObject(ObjectRef::Source)))
    {
        return None;
    }
    Some(crate::compiler_triggers::entry_energy_payment::gain_then_optional_damage(*gain))
}

fn fixed_mana_payment(event: &EventSpec, instructions: &[ir::Instruction]) -> Option<Lowered> {
    let [
        Effect {
            operation:
                Operation::PayCost {
                    player: AbilityController,
                    cost,
                    optional: false,
                },
            result,
        },
        Effect {
            operation: reflexive,
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let (announcement, effect) = followup(reflexive, result)?;
    let cost = super::mechanics::fixed_mana(cost)?;
    if let Some((AbilityAst::SpellEffects(spell), syntax, mechanic)) =
        super::role_tokens::spell(announcement, effect)
    {
        if is_source_entry(event) {
            return crate::compiler_role_entry_reflexive::entry_payment(
                cost, spell, syntax, mechanic,
            );
        }
        if controller_combat(event) {
            return Some(crate::compiler_mana_reflexive::step_payment(
                TriggerStep::BeginningOfCombat,
                TriggerControllerScope::SourceController,
                cost,
                spell,
                syntax,
                mechanic,
            ));
        }
        return None;
    }
    let trigger = fixed_mana_trigger(event)?;
    let (AbilityAst::SpellEffects(spell), syntax, mechanic) =
        fixed_mana_companion(announcement, effect)?
    else {
        return None;
    };
    Some(crate::compiler_mana_reflexive::pay_for_effect(
        trigger, cost, spell, syntax, mechanic,
    ))
}

fn fixed_mana_trigger(event: &EventSpec) -> Option<crate::TriggerSpec> {
    if is_source_entry(event) {
        let AbilityAst::TriggeredEffects { trigger, .. } =
            crate::compiler_triggers::source_zone_change_effects_ast(
                None,
                Some(crate::AbilityZone::Battlefield),
                Vec::new(),
            )
        else {
            return None;
        };
        return Some(*trigger);
    }
    if controller_combat(event) {
        return Some(ability_spec::step_trigger_spec(
            TriggerStep::BeginningOfCombat,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
        ));
    }
    if matches!(
        event,
        EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ObjectRef::Source),
        }
    ) {
        return Some(crate::compiler_triggers::source_attack_draw::source_attack_trigger());
    }
    None
}

fn fixed_mana_companion(announcement: &ir::Announcement, effect: &Operation) -> Option<Lowered> {
    let target = super::single_announced_target(announcement)?;
    match effect {
        Operation::DealDamage {
            amount: Constant(amount),
            ..
        } if *amount > 0 => super::damage::spell(target, effect),
        Operation::SetTapped { .. } => super::spell_program::object_spell(target, effect),
        _ => None,
    }
}

fn evidence(event: &EventSpec, instructions: &[ir::Instruction]) -> Option<Lowered> {
    let [
        Effect {
            operation:
                Operation::Keyword {
                    actor: One(AbilityController),
                    action:
                        ir::KeywordAction::CollectEvidence {
                            amount: Constant(amount),
                        },
                },
            result,
        },
        rest @ ..,
    ] = instructions
    else {
        return None;
    };
    let minimum_mana_value = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    let (step, attack, reflexive) = match rest {
        [] if controller_combat(event) => (TriggerStep::BeginningOfCombat, false, None),
        [Effect { operation, .. }]
            if matches!(
                event,
                EventSpec::Object {
                    event: ir::ObjectEvent::Attacks,
                    objects: ir::ObjectFilter::SameObject(ObjectRef::Source),
                }
            ) =>
        {
            let (announcement, operation) = followup(operation, result)?;
            (
                TriggerStep::Upkeep,
                true,
                Some(evidence_counter(announcement, operation)?),
            )
        }
        _ => return None,
    };
    Some(crate::compiler_collect_evidence::optional_evidence(
        step,
        TriggerControllerScope::SourceController,
        attack,
        minimum_mana_value,
        reflexive,
    ))
}

fn evidence_counter(
    announcement: &ir::Announcement,
    operation: &Operation,
) -> Option<ReflexiveSpec> {
    let target = super::single_target(announcement)?;
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !super::activation::controlled_creatures(&target.filter)
    {
        return None;
    }
    let (
        ObjectSet::One(ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        }),
        counter,
        amount,
    ) = super::counters::placement(operation)?
    else {
        return None;
    };
    let (mut ast, syntax, mechanic) = crate::compiler_triggers::entry_target_counter::entry_counter(
        vec![ability_spec::one(
            TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature]),
        )],
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(counter),
            amount: CounterChangeAmount::Fixed(amount),
            recipient: EffectRecipient::Target,
        }),
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.event = TriggerEventKind::EvidenceCollected;
    trigger.subject = TriggerSubject::Any;
    trigger.to_zone = None;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    Some(ReflexiveSpec {
        ordinal: 0,
        ability: Box::new(ast),
        syntax,
        mechanic,
    })
}

fn evidence_collected(body: &ir::Program, source: Source<'_>) -> Option<Lowered> {
    let operation = single_operation(body)?;
    if !matches!(
        operation,
        Operation::Keyword {
            actor: One(AbilityController),
            action: ir::KeywordAction::Investigate { times: None },
        }
    ) {
        return None;
    }
    let (AbilityAst::SpellEffects(spell), syntax, mechanic) =
        super::actions::spell(operation, source)?
    else {
        return None;
    };
    let mut trigger = ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.step = None;
    trigger.event = TriggerEventKind::EvidenceCollected;
    Some((
        ability_spec::trigger_ast_with_targets(trigger, spell.targets, spell.effects),
        syntax,
        mechanic,
    ))
}

fn controller_combat(event: &EventSpec) -> bool {
    matches!(
        event,
        EventSpec::Turn {
            point: ir::TurnPoint::CombatBegins,
            players: One(AbilityController)
        }
    )
}

fn followup<'a>(
    operation: &'a Operation,
    receipt: &ir::ResultId,
) -> Option<(&'a ir::Announcement, &'a Operation)> {
    let Operation::ReflexiveTrigger {
        performed: Some(performed),
        condition: None,
        announcement,
        body,
    } = operation
    else {
        return None;
    };
    (performed.0 == receipt.0).then_some((announcement, single_operation(body)?))
}
