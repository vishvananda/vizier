//! Keyword actions whose operands are fully represented by existing programs.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{AbilityZone, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType};

use super::{
    Lowered, Source, activation, attached_grants, creature_permanent, fixed_actions,
    is_source_entry, lone_target_slot, single_operation, single_target, target_domain, target_move,
    unannounced, zone_triggers,
};

pub(super) fn activated_program(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if let [_, _] = body.instructions.as_slice() {
        return attached_grants::power_exchange(
            activation::fixed_activation(cost, limits)?,
            announcement,
            body,
        );
    }
    let operation = single_operation(body)?;
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    if additional.is_none()
        && activation.loyalty_cost.is_some()
        && let Some(maximum) = bounded_control(announcement, operation)
    {
        let (ast, syntax, mechanic) = crate::compiler_control_bounded::gain_control(maximum);
        return Some((
            crate::compiler_activated::loyalty::activate_spell(activation, ast)?,
            syntax,
            mechanic,
        ));
    }
    let (targets, effect, syntax, mechanic) = if unannounced(announcement) {
        if additional.is_none() && damage_history_grant(operation) {
            return Some((
                crate::ability_spec::activated_effects(
                    activation,
                    Vec::new(),
                    vec![EffectSpec::CreateRuleEffect {
                        rule: vizier_rules::CapturedRuleKind::CantRegenerateDamagedBySource,
                        recipient: EffectRecipient::Source,
                        duration: crate::EffectDuration::UntilEndOfTurn,
                    }],
                    None,
                ),
                "activated.source_damage_regeneration_prohibition",
                "damage.source_damage_recovery_prohibition",
            ));
        }
        if matches!(additional, Some(crate::AdditionalCostSpec::Exhaust(_)))
            && matches!(operation, ir::Operation::CreateContinuousEffect {
                source: ir::ObjectRef::Source,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes,
                duration: ir::Duration::EndOfTurn,
                evaluation: ir::EffectEvaluation::LiveObjects,
            } if matches!(changes.as_slice(), [ir::Change::Rule(ir::RuleChange::AttackException {
                defenders: ir::AttackDefenders::Any, ignore: ir::AttackCheck::Defender,
            })]))
        {
            return Some((
                crate::AbilityAst::ActivatedEffects {
                    activation,
                    additional_costs: additional.into_iter().collect(),
                    targets: Vec::new(),
                    mode_choice: None,
                    effects: vec![EffectSpec::CanAttackAsThoughNoDefenderUntilEndOfTurn {
                        selector: None,
                    }],
                    duration: Some(crate::EffectDuration::UntilEndOfTurn),
                },
                "activated.self_ignore_defender_eot",
                "continuous.ignore_defender_until_end_of_turn",
            ));
        }
        if additional.is_none()
            && activation.loyalty_cost.is_some()
            && let Some(selector) = untap_controlled_creatures(operation)
        {
            let (ast, syntax, mechanic) =
                crate::compiler_object_set::untap_controlled_creatures(selector);
            return Some((
                crate::compiler_activated::loyalty::activate_spell(activation, ast)?,
                syntax,
                mechanic,
            ));
        }
        let (effect, syntax, mechanic) = match controller_action(operation)? {
            ir::KeywordAction::Prepare {
                object: ir::ObjectRef::Source,
            } => (
                EffectSpec::PrepareObject {
                    recipient: EffectRecipient::Source,
                },
                "activated.prepare_source",
                "prepare.object",
            ),
            ir::KeywordAction::TakeExtraTurn { times: None } if additional.is_none() => (
                EffectSpec::GrantExtraTurn,
                "activated.grant_extra_turn",
                "turn.grant_extra",
            ),
            ir::KeywordAction::Proliferate { times: None }
                if matches!(additional, Some(crate::AdditionalCostSpec::PayLife(_))) =>
            {
                (proliferate(), "spell.proliferate", "counter.proliferate")
            }
            action @ ir::KeywordAction::Amass { .. }
                if activation.loyalty_cost.is_some() && additional.is_none() =>
            {
                fixed_actions::spell(action, source)?
            }
            _ => return None,
        };
        (Vec::new(), effect, syntax, mechanic)
    } else {
        (
            vec![prepare_target(announcement, operation)?],
            EffectSpec::PrepareObject {
                recipient: EffectRecipient::Target,
            },
            "activated.prepare_target",
            "prepare.object",
        )
    };
    Some((
        crate::AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets,
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

pub(super) fn prepare_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let operation = single_operation(body)?;
    let (target, effect, syntax) = if let Some(target) = prepare_target(announcement, operation) {
        (
            target,
            EffectSpec::PrepareObject {
                recipient: EffectRecipient::Target,
            },
            "spell.prepare_target",
        )
    } else {
        let target = single_target(announcement)?;
        if !creature_permanent(target)
            || !matches!(
                controller_action(operation)?,
                ir::KeywordAction::Unprepare {
                    object: ir::ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0
                    }
                }
            )
        {
            return None;
        }
        (
            crate::ability_spec::one(super::creature_target()),
            EffectSpec::Primitive(crate::EffectPrimitive::RemoveDesignation {
                designation: crate::ObjectDesignation::Prepared,
                recipient: EffectRecipient::Target,
            }),
            "spell.unprepare_target",
        )
    };
    Some((
        crate::ability_spec::spell_effects(vec![target], vec![effect], None),
        syntax,
        "prepare.object",
    ))
}

fn prepare_target(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<crate::TargetSpec> {
    (creature_permanent(single_target(announcement)?)
        && matches!(
            controller_action(operation)?,
            ir::KeywordAction::Prepare {
                object: ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                }
            }
        ))
    .then(|| crate::ability_spec::one(super::creature_target()))
}

fn damage_history_grant(operation: &ir::Operation) -> bool {
    use ir::{
        Ability, Change, EffectSubjects, ObjectAction, ObjectFilter, ObjectRef, ObjectSet,
        RuleChange,
    };
    let ir::Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return false;
    };
    let [Change::GrantAbility(grant)] = changes.as_slice() else {
        return false;
    };
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: EffectSubjects::Objects(objects),
        changes,
    } = grant.as_ref()
    else {
        return false;
    };
    let Some(ObjectFilter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    matches!(
        super::counters::damage_history(filters),
        Some(ObjectRef::Source)
    ) && matches!(
        changes.as_slice(),
        [Change::Rule(RuleChange::Prohibit(ObjectAction::Regenerate))]
    )
}

fn bounded_control(announcement: &ir::Announcement, operation: &ir::Operation) -> Option<u16> {
    let target = lone_target_slot(announcement)?;
    let ir::Count::UpTo(ir::Expr::Constant(maximum)) = target.count else {
        return None;
    };
    if target.players.is_some()
        || !creature_permanent(target)
        || !matches!(operation,
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::Targets(ir::TargetSlot(0))),
            changes, duration: ir::Duration::Indefinite, evaluation: ir::EffectEvaluation::Snapshot,
        } if matches!(changes.as_slice(), [ir::Change::SetController(ir::PlayerRef::AbilityController)]))
    {
        return None;
    }
    super::spell_program::bounded_count(maximum)
}

fn untap_controlled_creatures(operation: &ir::Operation) -> Option<crate::ObjectSetSelector> {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One};
    let ir::Operation::SetTapped {
        objects,
        tapped: false,
    } = operation
    else {
        return None;
    };
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let ([
        Filter::CardType(CardType::Creature),
        Filter::ControlledBy(One(AbilityController)),
    ]
    | [
        Filter::ControlledBy(One(AbilityController)),
        Filter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    Some(crate::compiler_object_set::creature_selector(
        None,
        Some(EffectRecipient::AbilityController),
    ))
}

pub(super) fn airbend_target(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<crate::TargetSpec> {
    use ir::{Count, EventZone, Expr::Constant, ObjectKind, ObjectRef, ObjectSet, Operation};
    use ir::{PlayerRef::AbilityController, PlayerSet::One, TargetSlot};

    let target = lone_target_slot(announcement)?;
    if target.players.is_some() {
        return None;
    }
    let (minimum, maximum) = match (&target.count, single_operation(body)?) {
        (
            count @ (Count::Exactly(Constant(1)) | Count::UpTo(Constant(1))),
            Operation::Keyword {
                actor: One(AbilityController),
                action:
                    ir::KeywordAction::Airbend {
                        object:
                            ObjectRef::Target {
                                slot: TargetSlot(0),
                                index: 0,
                            },
                    },
            },
        ) => (u16::from(matches!(count, Count::Exactly(_))), 1),
        (
            Count::UpTo(Constant(2)),
            Operation::KeywordEach {
                actor: One(AbilityController),
                action: ir::ObjectKeywordAction::Airbend,
                objects: ObjectSet::Targets(TargetSlot(0)),
            },
        ) => (0, 2),
        _ => return None,
    };
    let predicate = if target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield) {
        target_move::destruction_filter(&target.filter)?
    } else if maximum == 1 && target_domain(target, &ObjectKind::Spell, EventZone::Stack) {
        super::spell_program::counter_filter(&target.filter)?.0
    } else {
        return None;
    };
    let mut target = crate::ability_spec::one(predicate);
    target.minimum = minimum;
    target.maximum = maximum;
    Some(target)
}

pub(super) fn airbend_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    Some((
        crate::ability_spec::spell_effects(
            vec![airbend_target(announcement, body)?],
            vec![EffectSpec::Airbend { optional: false }],
            None,
        ),
        "spell.airbend",
        "airbend",
    ))
}

pub(super) fn connive_then_phase_out(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Count, EventZone, Expr, Instruction::Effect, ObjectKeywordAction, ObjectKind, ObjectSet,
        Operation, PlayerRef::AbilityController, PlayerSet::One,
    };

    let target = super::lone_target_slot(announcement)?;
    if target.players.is_some()
        || !matches!(target.count, Count::Exactly(Expr::AnnouncedX))
        || !super::target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield)
        || !activation::controlled_creatures(&target.filter)
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::KeywordEach {
                    actor: One(AbilityController),
                    objects: ObjectSet::Targets(conniving),
                    action: ObjectKeywordAction::Connive,
                },
            ..
        },
        Effect {
            operation: Operation::WithSelections { steps, action },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Players(One(AbilityController)),
            objects: ObjectSet::Targets(eligible),
            count: Count::AnyNumber,
            constraints,
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    (conniving.0 == target.slot.0
        && eligible.0 == target.slot.0
        && constraints.is_empty()
        && matches!(action.as_ref(), Operation::KeywordEach {
            actor: One(AbilityController), objects: ObjectSet::Prepared(selected),
            action: ObjectKeywordAction::PhaseOut { until: None },
        } if selected.0 == binding.0))
    .then(crate::compiler_connive_plan::connive_then_phase_out)
}

pub(super) fn source_entry_phasing(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    if !is_source_entry(event) || !creature_permanent(target) {
        return None;
    }
    let ir::Operation::EffectOn {
        subject: ir::EffectSubject::Objects(objects),
        effects,
        until: Some(ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)),
    } = operation
    else {
        return None;
    };
    let [ir::Operand::Vocabulary { family, form }] = effects.as_slice() else {
        return None;
    };
    (super::first_target(objects) && family == "PhasedOutEffect" && form == "TapAsPhasesIn")
        .then(|| crate::compiler_phasing::source_entry_phasing(super::creature_target(), true))
}

pub(super) fn creature_designation_spell(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = super::lone_target_slot(announcement)?;
    if target.players.is_some() || !creature_permanent(target) {
        return None;
    }
    let ir::Operation::KeywordEach {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action,
        objects,
    } = operation
    else {
        return None;
    };
    match (action, &target.count) {
        (ir::ObjectKeywordAction::Suspect, ir::Count::Exactly(ir::Expr::Constant(1)))
            if super::first_target(objects) =>
        {
            Some(crate::compiler_suspect::suspect_creature(1))
        }
        (ir::ObjectKeywordAction::Suspect, ir::Count::UpTo(ir::Expr::Constant(1))) if matches!(objects, ir::ObjectSet::Targets(slot) if slot.0 == target.slot.0) => {
            Some(crate::compiler_suspect::suspect_creature(0))
        }
        (ir::ObjectKeywordAction::Unsuspect, ir::Count::Exactly(ir::Expr::Constant(1)))
            if super::first_target(objects) =>
        {
            Some(crate::compiler_suspect::unsuspect_creature())
        }
        _ => None,
    }
}

pub(super) fn goad_spell(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{
        Count, Expr::Constant, ObjectRef, Operation, PlayerRef::AbilityController, PlayerSet::One,
        TargetSlot,
    };

    let target = lone_target_slot(announcement)?;
    if target.players.is_some() || !creature_permanent(target) {
        return None;
    }
    let Operation::Keyword {
        actor: One(AbilityController),
        action:
            ir::KeywordAction::Goad {
                object:
                    ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0,
                    },
            },
    } = operation
    else {
        return None;
    };
    let up_to_one = match target.count {
        Count::Exactly(Constant(1)) => false,
        Count::UpTo(Constant(1)) => true,
        _ => return None,
    };
    Some(crate::compiler_goad::goad_creature_spell(up_to_one))
}

pub(super) fn spell(operation: &ir::Operation, source: Source<'_>) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef::AbilityController, PlayerSet};
    if let Some(count) = manifest_library_top(operation, true) {
        return Some(crate::compiler_cloak::cloak_spell(
            crate::ability_spec::ManifestSource::LibraryTop,
            count,
        ));
    }
    if let Some(count) = manifest_library_top(operation, false) {
        return Some(crate::compiler_manifest::manifest_spell(
            crate::ability_spec::ManifestSource::LibraryTop,
            count,
        ));
    }
    if let ir::Operation::KeywordEach {
        actor: PlayerSet::One(AbilityController),
        action: ir::ObjectKeywordAction::Goad { until: None },
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ObjectFilter::AllOf(filters),
            },
    } = operation
    {
        let creature =
            |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
        let other_controller = |filter: &ObjectFilter| {
            matches!(
                filter,
                ObjectFilter::ControlledBy(PlayerSet::OthersThan(AbilityController))
            )
        };
        return (filters.len() == 2
            && filters.iter().any(creature)
            && filters.iter().any(other_controller))
        .then(crate::compiler_goad::goad_other_creatures);
    }
    if let ir::Operation::Repeat {
        times: ir::Expr::Constant(2),
        body,
    } = operation
        && let Some(ir::KeywordAction::Incubate { amount }) = controller_action(body)
    {
        use crate::{CharacteristicCount, CharacteristicExpression, ResolutionNumberExpression};
        let amount = match amount {
            ir::Expr::Constant(value) if *value >= 0 => {
                ResolutionNumberExpression::Constant(*value)
            }
            expression
                if super::characteristics::expression(expression, source)
                    == Some(CharacteristicExpression::Count(
                        CharacteristicCount::SourceControllerLands,
                    )) =>
            {
                ResolutionNumberExpression::SourceCharacteristicCount {
                    count: CharacteristicCount::SourceControllerLands,
                }
            }
            _ => return None,
        };
        return Some((
            crate::ability_spec::spell_effects(
                Vec::new(),
                vec![crate::compiler_incubate::with_amount(amount); 2],
                None,
            ),
            "spell.incubate",
            "object.incubate",
        ));
    }
    let action = controller_action(operation)?;
    let (effect, syntax, mechanic) = match action {
        ir::KeywordAction::Learn => (EffectSpec::Learn, "spell.learn", "card_flow.learn"),
        ir::KeywordAction::Blight {
            amount: ir::Expr::Constant(amount),
        } => (
            EffectSpec::PerformBlight {
                amount: u16::try_from(*amount).ok().filter(|amount| *amount > 0)?,
            },
            "spell.controlled_creature_counter_placement",
            "counter.controlled_creature_minus_one",
        ),
        ir::KeywordAction::Investigate { times: None } => (
            crate::compiler_investigate::effect(),
            "spell.investigate",
            "object.investigate",
        ),
        ir::KeywordAction::Venture => (
            EffectSpec::VentureIntoDungeon,
            "spell.venture_into_dungeon",
            "venture-into-the-dungeon",
        ),
        ir::KeywordAction::Recruit => (
            crate::compiler_recruit::recruit(),
            "spell.recruit",
            "card_flow.recruit",
        ),
        _ => fixed_actions::spell(action, source)?,
    };
    Some((
        crate::ability_spec::spell_effects(Vec::new(), vec![effect], None),
        syntax,
        mechanic,
    ))
}

pub(super) fn manifest_library_top(operation: &ir::Operation, cloaks: bool) -> Option<u16> {
    use ir::{Expr::Constant, PlayerRef::AbilityController, PlayerSet};
    let ir::Operation::Manifest {
        actor: PlayerSet::One(AbilityController),
        source:
            ir::ManifestSource::TopOfLibrary {
                player: AbilityController,
                count: Constant(count),
            },
        cloak,
        entry,
    } = operation
    else {
        return None;
    };
    if *cloak != cloaks
        || entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        || !(1..=32).contains(count)
    {
        return None;
    }
    u16::try_from(*count).ok()
}

pub(super) fn force_face_up(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef::AbilityController, PlayerSet};
    let target = super::single_target(announcement)?;
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(&target.filter, Filter::AllOf(filters) if matches!(filters.as_slice(),
        [Filter::CardType(CardType::Creature), Filter::State(ir::ObjectState::FaceDown)] |
        [Filter::State(ir::ObjectState::FaceDown), Filter::CardType(CardType::Creature)]))
    {
        return None;
    }
    matches!(
        operation,
        ir::Operation::Keyword {
            actor: PlayerSet::One(AbilityController),
            action: ir::KeywordAction::TurnFaceUp {
                object: ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                },
            },
        }
    )
    .then(crate::compiler_cloak::force_face_up)
}

pub(super) fn face_down_from_hand(operation: &ir::Operation, cloaks: bool) -> Option<()> {
    use ir::{
        EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    let Operation::WithSelections { steps, action } = operation else {
        return None;
    };
    let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Players(One(AbilityController)),
            constraints,
            count: ir::Count::Exactly(Constant(1)),
            objects:
                ObjectSet::Zone {
                    scope:
                        ZoneScope::Players {
                            zone: EventZone::Hand,
                            players: One(AbilityController),
                        },
                    kind: ObjectKind::Card,
                    filter: ObjectFilter::Any,
                },
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    let Operation::Manifest {
        actor: One(AbilityController),
        cloak,
        source: ir::ManifestSource::Cards(ObjectSet::Prepared(prepared)),
        entry,
    } = action.as_ref()
    else {
        return None;
    };
    (*cloak == cloaks
        && binding.0 == prepared.0
        && constraints.is_empty()
        && entry.controller.is_none()
        && !entry.tapped
        && entry.counters.is_empty()
        && entry.states.is_empty())
    .then_some(())
}

pub(super) fn activated_face_down_hand(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let cloaks = face_down_from_hand(operation, true).is_some();
    if !cloaks {
        face_down_from_hand(operation, false)?;
    }
    let (activation, None) = super::activation::fixed_cost(cost, limits)? else {
        return None;
    };
    let hand = crate::ability_spec::ManifestSource::Hand;
    Some(if cloaks {
        crate::compiler_cloak::cloak_activated(activation, hand, 1)
    } else {
        crate::compiler_manifest::activated(activation, hand, 1)
    })
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    let action = controller_action(operation)?;
    let (effect, syntax, mechanic) = match action {
        ir::KeywordAction::ManifestDread { times: None } => {
            return Some(crate::compiler_manifest::activated(
                activation::fixed_activation(cost, limits)?,
                crate::ability_spec::ManifestSource::Dread,
                1,
            ));
        }
        ir::KeywordAction::Investigate { times: None } => (
            crate::compiler_investigate::effect(),
            "activated.investigate",
            "object.investigate",
        ),
        ir::KeywordAction::Proliferate { times: None } => (
            proliferate(),
            "activated.proliferate",
            "counter.proliferate",
        ),
        ir::KeywordAction::Venture => (
            EffectSpec::VentureIntoDungeon,
            "activated.venture_into_dungeon",
            "venture-into-the-dungeon",
        ),
        ir::KeywordAction::Recruit => (
            crate::compiler_recruit::recruit(),
            "activated.recruit",
            "card_flow.recruit",
        ),
        _ => return fixed_actions::activated(action, cost, limits, source),
    };
    Some((
        crate::ability_spec::activated_effects(
            activation::fixed_activation(cost, limits)?,
            Vec::new(),
            vec![effect],
            None,
        ),
        syntax,
        mechanic,
    ))
}

pub(in crate::compiler) fn spell_ascend_tail(
    ability: &ir::Ability,
) -> Option<(&ir::Announcement, &[ir::Instruction])> {
    let ir::Ability::Spell { announcement, body } = super::without_presentation(ability) else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }, rest @ ..] = body.instructions.as_slice()
    else {
        return None;
    };
    (!rest.is_empty()
        && announcement.modes.is_none()
        && matches!(
            controller_action(operation),
            Some(ir::KeywordAction::Ascend)
        ))
    .then_some((announcement, rest))
}

pub(in crate::compiler) fn lower_ascend_tail(
    ability: &ir::Ability,
    source: Source<'_>,
) -> Option<Lowered> {
    source.clause?;
    let (announcement, rest) = spell_ascend_tail(ability)?;
    let tail = ir::Program {
        instructions: rest.to_vec(),
    };
    super::spell_program::lower(announcement, &tail, false, source)
}

pub(in crate::compiler) fn split_venture(
    ability: &ir::Ability,
    source: Source<'_>,
    next_clause: Option<&str>,
) -> Option<Vec<Lowered>> {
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
    let operation = single_operation(body)?;
    if !unannounced(announcement)
        || !matches!(
            controller_action(operation),
            Some(ir::KeywordAction::Venture)
        )
        || zone_triggers::is_source_death(first) == zone_triggers::is_source_death(second)
    {
        return None;
    }
    [first, second]
        .into_iter()
        .zip([source.clause?, next_clause?])
        .map(|(event, clause)| {
            let subject = if zone_triggers::is_source_death(event) {
                venture_actor(clause, "When", " dies")?
            } else {
                matches!(
                    event,
                    ir::EventSpec::Object {
                        event: ir::ObjectEvent::Attacks,
                        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                    }
                )
                .then_some(())?;
                venture_actor(clause, "Whenever", " attacks")?
            };
            let mut lowered = triggered(
                event,
                operation,
                None,
                Source {
                    clause: Some(clause),
                    ..source
                },
            )?;
            if let Some(syntax) = venture_name_syntax(subject, source.name) {
                lowered.1 = syntax;
            } else if !matches!(
                subject,
                "this creature" | "this artifact" | "this land" | "this enchantment" | "this Aura"
            ) {
                return None;
            }
            Some(lowered)
        })
        .collect()
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::KeywordAction as Action;
    if let Some(lowered) = triggered_library_action(event, operation, source_type) {
        return Some(lowered);
    }
    let entry = is_source_entry(event);
    let death = zone_triggers::is_source_death(event);
    let action = controller_action(operation)?;
    if matches!(action, Action::Investigate { times: None })
        && super::damage::source_combat_player(event)
    {
        return Some((
            crate::compiler_triggers::damage_trigger_ast(
                crate::TriggerSubject::SourceCombatDamage,
                Some(crate::TargetSpecPredicate::Player),
                crate::compiler_investigate::effect(),
            ),
            "trigger.source_combat_damage_player_investigate",
            "object.investigate",
        ));
    }
    if matches!(
        action,
        Action::Prepare {
            object: ir::ObjectRef::Source
        }
    ) {
        return prepare_source_trigger(event, entry);
    }
    if matches!(action, Action::Venture)
        && let Some(lowered) = recurring_venture(event, source)
    {
        return Some(lowered);
    }
    if matches!(action, Action::Recruit)
        && matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Attacks,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: None,
            }
        )
    {
        return Some((
            crate::compiler_recruit::controller_attack(crate::compiler_recruit::recruit()),
            "trigger.recruit",
            "card_flow.recruit",
        ));
    }
    let (effect, syntax, mechanic) = match (action, entry, death) {
        (
            Action::Explore {
                object: ir::ObjectRef::Source,
                times: None,
            },
            true,
            _,
        ) if source_type == Some(PermanentType::Creature) => (
            EffectSpec::Explore,
            "trigger.source_enters_explore",
            "explore",
        ),
        (Action::Investigate { times: None }, true, _) => (
            crate::compiler_investigate::effect(),
            "trigger.source_enters_investigate",
            "object.investigate",
        ),
        (Action::Investigate { times: None }, _, true) => (
            crate::compiler_investigate::effect(),
            "trigger.source_dies_investigate",
            "object.investigate",
        ),
        (Action::Proliferate { times: None }, _, true) => (
            proliferate(),
            "trigger.source_dies_proliferate",
            "counter.proliferate",
        ),
        (Action::Venture, true, _) => (
            EffectSpec::VentureIntoDungeon,
            "trigger.source_enters_venture_into_dungeon",
            "venture-into-the-dungeon",
        ),
        (Action::Venture, _, true) => (
            EffectSpec::VentureIntoDungeon,
            "trigger.source_dies_venture_into_dungeon",
            "venture-into-the-dungeon",
        ),
        (Action::Recruit, true, _) | (Action::Recruit, _, true) => (
            crate::compiler_recruit::recruit(),
            "trigger.recruit",
            "card_flow.recruit",
        ),
        (Action::BecomeMonarch, true, _) => (
            designation(crate::MagicDesignation::Monarch),
            "trigger.source_enters_monarch",
            "trigger.source_enters_monarch",
        ),
        (Action::TakeInitiative, true, _) => (
            designation(crate::MagicDesignation::Initiative),
            "trigger.source_enters_take_initiative",
            "take-initiative",
        ),
        _ => return fixed_actions::triggered(event, action, source),
    };
    let ast = if entry {
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(AbilityZone::Battlefield),
            effect,
        )
    } else {
        crate::compiler_triggers::source_death_trigger_ast(effect)
    };
    Some((ast, syntax, mechanic))
}

fn prepare_source_trigger(event: &ir::EventSpec, entry: bool) -> Option<Lowered> {
    let mut trigger = crate::compiler_earthbend::zone_trigger();
    if entry {
        trigger.to_zone = Some(AbilityZone::Battlefield);
    } else if matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        }
    ) {
        trigger.event = crate::TriggerEventKind::AttackersDeclared;
    } else if let ir::EventSpec::Turn { point, players } = event {
        use crate::{SourceTapCondition, TriggerControllerScope, TriggerStep, TriggerSubject};

        let step = match point {
            ir::TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
            ir::TurnPoint::DrawStepBegins => TriggerStep::Draw,
            ir::TurnPoint::CombatBegins => TriggerStep::BeginningOfCombat,
            ir::TurnPoint::EndStepBegins => TriggerStep::End,
            _ => return None,
        };
        let scope = match players {
            ir::PlayerSet::One(ir::PlayerRef::AbilityController) => {
                TriggerControllerScope::SourceController
            }
            ir::PlayerSet::All if step != TriggerStep::BeginningOfCombat => {
                TriggerControllerScope::Any
            }
            _ => return None,
        };
        trigger = crate::ability_spec::step_trigger_spec(step, scope, SourceTapCondition::Any);
        trigger.subject = TriggerSubject::Source;
    } else {
        return None;
    }
    Some((
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::PrepareObject {
                recipient: EffectRecipient::Source,
            }],
        ),
        "trigger.prepare",
        "prepare.object",
    ))
}

fn triggered_library_action(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    use ir::{
        EventSpec, Expr::Constant, ObjectEvent, ObjectFilter, ObjectRef, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    if matches!(
        event,
        EventSpec::Turn {
            players: One(AbilityController),
            point: ir::TurnPoint::UpkeepBegins,
        }
    ) {
        use super::spell_program::bounded_count;
        use crate::compiler_ordered_zones;

        let (effect, syntax) = match operation {
            Operation::Surveil {
                players: One(AbilityController),
                amount: Constant(count),
            } => (
                compiler_ordered_zones::surveil::effect(bounded_count(*count)?),
                "trigger.upkeep_controller_surveil",
            ),
            Operation::Scry {
                players: One(AbilityController),
                amount: Constant(count),
            } => (
                compiler_ordered_zones::scry_effect(bounded_count(*count)?),
                "trigger.upkeep_controller_scry",
            ),
            Operation::Mill {
                players: One(AbilityController),
                amount: Constant(count),
            } => (
                EffectSpec::Primitive(EffectPrimitive::Mill {
                    count: NumberExpr::Constant(i64::from(bounded_count(*count)?)),
                    recipient: EffectRecipient::AbilityController,
                }),
                "trigger.upkeep_controller_mill",
            ),
            _ => return None,
        };
        return Some((
            crate::ability_spec::step_trigger_ast(
                crate::TriggerStep::Upkeep,
                crate::TriggerControllerScope::SourceController,
                crate::SourceTapCondition::Any,
                effect,
            ),
            syntax,
            syntax,
        ));
    }
    match (event, operation) {
        (
            EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            Operation::Scry {
                players: One(AbilityController),
                amount: Constant(count),
            },
        ) if source_type == Some(PermanentType::Creature) => {
            Some(crate::compiler_ordered_zones::attack_scry(
                super::spell_program::bounded_count(*count)?,
            ))
        }
        (
            EventSpec::Object {
                event: ObjectEvent::Attacks,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            },
            Operation::Surveil {
                players: One(AbilityController),
                amount: Constant(count),
            },
        ) => {
            use crate::compiler_ordered_zones::{source_attack, surveil};
            let effect = surveil::effect(super::spell_program::bounded_count(*count)?);
            let form = "trigger.source_attacks_surveil";
            Some((source_attack(effect), form, form))
        }
        _ => None,
    }
}

fn recurring_venture(event: &ir::EventSpec, source: Source<'_>) -> Option<Lowered> {
    use crate::{TriggerEventKind, TriggerSubject};
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectKind, ObjectRef};

    let (event, subject, ending, syntax) = match event {
        EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => (
            TriggerEventKind::AttackersDeclared,
            TriggerSubject::Source,
            " attacks",
            "trigger.source_attacks_venture_into_dungeon",
        ),
        EventSpec::Damage(ir::DamageEvent {
            source_kind: ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: ir::DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::Source)),
            kind: ir::DamageKind::Any,
            grouping: ir::DamageGrouping::Recipient,
            subject: ir::DamageSubject::Recipient,
        }) => (
            TriggerEventKind::Damage,
            TriggerSubject::DamageRecipientSource,
            " is dealt damage",
            "trigger.source_damaged_venture_into_dungeon",
        ),
        _ => return None,
    };
    let printed_subject = venture_actor(source.clause?, "Whenever", ending)?;
    let syntax = venture_name_syntax(printed_subject, source.name).unwrap_or(syntax);
    Some((
        crate::compiler_dungeon::venture::event_ast(event, subject),
        syntax,
        "venture-into-the-dungeon",
    ))
}

fn venture_actor<'a>(clause: &'a str, intro: &str, verb: &str) -> Option<&'a str> {
    let (event, _) = clause.rsplit_once(", ")?;
    let (when, action) = event.split_once(' ')?;
    (when == intro).then_some(())?;
    action.strip_suffix(verb)
}

fn venture_name_syntax(actor: &str, name: &str) -> Option<&'static str> {
    if actor == name {
        Some("trigger.source_named_venture_into_dungeon")
    } else if name
        .split_once(", ")
        .is_some_and(|(short, _)| short == actor)
    {
        Some("trigger.source_short_named_venture_into_dungeon")
    } else {
        None
    }
}

pub(super) fn controller_action(operation: &ir::Operation) -> Option<&ir::KeywordAction> {
    let ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action,
    } = operation
    else {
        return None;
    };
    Some(action)
}

fn proliferate() -> EffectSpec {
    EffectSpec::Proliferate {
        times: NumberExpr::Constant(1),
    }
}

fn designation(designation: crate::MagicDesignation) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::AssignExclusiveDesignation {
        designation,
        recipient: EffectRecipient::AbilityController,
    })
}
