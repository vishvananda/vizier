//! Lower the existing friendly-target and second-spell observations.

use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, AbilityZone, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, SourceTapCondition, TargetSpec, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerObservationCondition, TriggerStep, TriggerSubject,
};

use super::{Lowered, Source, damage, discard, permanents, spell, tokens, unannounced};

type Effects = (Vec<TargetSpec>, Vec<EffectSpec>, Option<EffectDuration>);

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use TriggerControllerScope::{Any, SourceController};
    use TriggerObservationCondition::{FriendlyTargetOrdinal, SpellCastOrdinal};

    let clause = source.clause?;
    let (event, subject, observation, scope, syntax, mechanic) = if first_friendly_target(event) {
        let syntax = "trigger.source_first_friendly_target";
        (
            TriggerEventKind::BecomesTarget,
            TriggerSubject::Source,
            FriendlyTargetOrdinal(1),
            SourceController,
            syntax,
            if clause.starts_with("Valiant — ") {
                "trigger.valiant"
            } else {
                syntax
            },
        )
    } else {
        let scope = second_spell(event)?;
        let (syntax, mechanic) = match scope {
            SourceController => (
                "trigger.controller_second_spell",
                if clause.starts_with("Flurry — ") {
                    "trigger.flurry"
                } else {
                    "trigger.controller_second_spell"
                },
            ),
            Any => (
                "trigger.fixed_damage_target_opponent",
                "trigger.second_spell_target_opponent_damage",
            ),
            _ => return None,
        };
        (
            TriggerEventKind::SpellCast,
            TriggerSubject::Any,
            SpellCastOrdinal(2),
            scope,
            syntax,
            mechanic,
        )
    };
    let (targets, effects, duration) = effects(
        announcement,
        body,
        reminder,
        source,
        subject == TriggerSubject::Source,
    )?;
    if scope == Any
        && (!matches!(targets.as_slice(), [target] if target.predicate == TargetSpecPredicate::OpponentPlayer)
            || !matches!(
                effects.as_slice(),
                [EffectSpec::Primitive(EffectPrimitive::DealDamage {
                    recipient: EffectRecipient::Target,
                    ..
                })]
            ))
    {
        return None;
    }
    let mut trigger =
        crate::ability_spec::step_trigger_spec(TriggerStep::Upkeep, scope, SourceTapCondition::Any);
    trigger.step = None;
    trigger.event = event;
    trigger.subject = subject;
    trigger.observation_condition = Some(observation);
    Some((
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Battlefield],
            targets,
            mode_choice: None,
            effects,
            duration,
        },
        syntax,
        mechanic,
    ))
}

fn first_friendly_target(event: &ir::EventSpec) -> bool {
    let ir::EventSpec::FirstEachTurn(event) = event else {
        return false;
    };
    let ir::EventSpec::BecomesTarget {
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        kind: ir::TargetingKind::SpellOrAbility,
        by,
    } = event.as_ref()
    else {
        return false;
    };
    matches!(by.as_ref(), ir::Operand::Term { family, form, operands }
        if family == "SpellsAndAbilities" && form == "ControlledByAPlayer"
            && matches!(operands.as_slice(), [ir::Operand::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))]))
}

fn second_spell(event: &ir::EventSpec) -> Option<TriggerControllerScope> {
    let ir::EventSpec::NthEachTurn {
        event,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(2),
            },
    } = event
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::Any,
    } = event.as_ref()
    else {
        return None;
    };
    match players {
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => {
            Some(TriggerControllerScope::SourceController)
        }
        ir::PlayerSet::All => Some(TriggerControllerScope::Any),
        _ => None,
    }
}

pub(super) fn qualified_cast(
    event: &ir::EventSpec,
) -> Option<(
    &ir::ObjectFilter,
    TriggerControllerScope,
    TriggerObservationCondition,
)> {
    use ir::{Comparison, EventSpec, Expr, NumberTest, ObjectFilter, ObjectState};
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::SpellCastQualifier;

    let (event, ordinal) = match event {
        EventSpec::FirstEachTurn(event) => (event, 1),
        EventSpec::NthEachTurn {
            event,
            test:
                NumberTest::Compare {
                    comparison: Comparison::Equal,
                    value: Expr::Constant(ordinal),
                },
        } => (
            event,
            u32::try_from(*ordinal)
                .ok()
                .filter(|ordinal| *ordinal > 0)?,
        ),
        _ => return None,
    };
    let (spells, scope) = super::cast_observers::cast_subject(event)?;
    if scope == TriggerControllerScope::Any {
        return None;
    }
    let qualifier = match spells {
        ObjectFilter::State(ObjectState::HasX) => SpellCastQualifier::ManaCostContainsX,
        ObjectFilter::CardType(CardType::Enchantment) => SpellCastQualifier::Enchantment,
        ObjectFilter::Not(filter)
            if matches!(filter.as_ref(), ObjectFilter::CardType(CardType::Creature)) =>
        {
            SpellCastQualifier::Noncreature
        }
        ObjectFilter::CardType(CardType::Instant) => SpellCastQualifier::Instant,
        ObjectFilter::AnyOf(filters)
            if matches!(
                filters.as_slice(),
                [
                    ObjectFilter::CardType(CardType::Instant),
                    ObjectFilter::CardType(CardType::Sorcery)
                ] | [
                    ObjectFilter::CardType(CardType::Sorcery),
                    ObjectFilter::CardType(CardType::Instant)
                ]
            ) =>
        {
            SpellCastQualifier::InstantOrSorcery
        }
        ObjectFilter::Property {
            property: ir::Property::ColorCount,
            test:
                NumberTest::Compare {
                    comparison: Comparison::Greater,
                    value: Expr::Constant(1),
                },
        } => SpellCastQualifier::Multicolored,
        _ => return None,
    };
    Some((
        spells,
        scope,
        TriggerObservationCondition::QualifiedSpellCastOrdinal { qualifier, ordinal },
    ))
}

fn effects(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
    subject_is_source: bool,
) -> Option<Effects> {
    use ir::Instruction::Effect;
    match body.instructions.as_slice() {
        [Effect { operation, .. }] => {
            effect(announcement, operation, reminder, source, subject_is_source)
        }
        [
            Effect {
                operation: first, ..
            },
            Effect {
                operation: second, ..
            },
        ] if unannounced(announcement) => {
            let (targets, mut effects, None) =
                effect(announcement, first, reminder, source, subject_is_source)?
            else {
                return None;
            };
            let (_, tail, None) =
                effect(announcement, second, reminder, source, subject_is_source)?
            else {
                return None;
            };
            effects.extend(tail);
            crate::compiler_trigger_effect_sequence::sequences(&targets, &effects, None)
                .then_some((targets, effects, None))
        }
        _ if unannounced(announcement) => Some((
            Vec::new(),
            vec![discard::optional_discard_draw(body)?],
            None,
        )),
        _ => None,
    }
}

fn effect(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    reminder: bool,
    source: Source<'_>,
    subject_is_source: bool,
) -> Option<Effects> {
    use ir::{ObjectRef, ObjectSet, Operation};
    match operation {
        Operation::PutCounters { placements } if unannounced(announcement) => {
            let [
                ir::CounterPlacement {
                    kind,
                    amount: ir::Expr::Constant(amount),
                    recipients: ir::Recipients::Objects(ObjectSet::One(object)),
                    selection: None,
                },
            ] = placements.as_slice()
            else {
                return None;
            };
            refers_to_source(object, subject_is_source).then_some(())?;
            let amount = i64::from(u32::try_from(*amount).ok().filter(|count| *count > 0)?);
            Some((
                Vec::new(),
                vec![EffectSpec::Primitive(
                    EffectPrimitive::ChangeObjectCounters {
                        optional: false,
                        counter: Some(permanents::counter(kind)?),
                        amount: crate::CounterChangeAmount::Fixed(amount),
                        recipient: EffectRecipient::Source,
                    },
                )],
                None,
            ))
        }
        Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } if unannounced(announcement) => pump(objects, changes, subject_is_source),
        Operation::Draw { .. }
        | Operation::GainLife { .. }
        | Operation::CreateTokens { .. }
        | Operation::Scry { .. }
        | Operation::SetTapped { .. } => {
            spell_effects(spell(announcement, operation, reminder, source)?)
        }
        Operation::DealDamage { .. } => {
            damage::from_source(operation)?;
            spell_effects(spell(announcement, operation, reminder, source)?)
        }
        _ => None,
    }
}

fn refers_to_source(object: &ir::ObjectRef, subject_is_source: bool) -> bool {
    matches!(object, ir::ObjectRef::Source)
        || (subject_is_source && matches!(object, ir::ObjectRef::EventSubject))
}

fn pump(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    subject_is_source: bool,
) -> Option<Effects> {
    use ir::{EventZone, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet, ZoneScope};
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
    ] = changes
    else {
        return None;
    };
    let values = [*power, *toughness].map(NumberExpr::Constant);
    match objects {
        ObjectSet::One(object) if refers_to_source(object, subject_is_source) => {
            let [power, toughness] = values;
            Some((
                Vec::new(),
                vec![EffectSpec::Pump {
                    power,
                    toughness,
                    recipient: EffectRecipient::Source,
                }],
                Some(EffectDuration::UntilEndOfTurn),
            ))
        }
        ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: ObjectFilter::AllOf(filters),
        } => {
            let friendly = |filter: &ObjectFilter| {
                matches!(
                    filter,
                    ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                )
            };
            let ([ObjectFilter::Subtype(subtype), controller]
            | [controller, ObjectFilter::Subtype(subtype)]) = filters.as_slice()
            else {
                return None;
            };
            friendly(controller).then_some(())?;
            let mut selector = crate::compiler_temporary_pump::opponents_creatures_selector();
            selector.controller = Some(EffectRecipient::AbilityController);
            selector.permanent_types.clear();
            selector
                .required_subtypes
                .push(tokens::creature_subtype(subtype)?.to_owned());
            spell_effects(crate::compiler_temporary_pump::object_set_spell(
                crate::MagicCharacteristicSetSelection {
                    color: None,
                    attacking: false,
                    blocking: false,
                    exclude_source: false,
                    selector: Some(selector),
                    relation: crate::MagicCharacteristicSetRelation::Any,
                },
                values,
                None,
            ))
        }
        _ => None,
    }
}

fn spell_effects((ast, _, _): Lowered) -> Option<Effects> {
    let AbilityAst::SpellEffects(crate::SpellEffectSpec {
        additional_costs,
        targets,
        target_count_cost_increase: None,
        mode_choice: None,
        effects,
        duration,
        casting_restriction: None,
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
    }) = ast
    else {
        return None;
    };
    additional_costs
        .is_empty()
        .then_some((targets, effects, duration))
}
