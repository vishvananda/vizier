//! Combat-wide reactions and the operands bound to their declared attackers.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, single_operation, unannounced, without_presentation};

pub(super) fn attack_declaration_destroy(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        AttackDefenders, BatchPer, Condition, EventSpec, ObjectEvent, ObjectFilter as Filter,
        ObjectState, PlayerRef, PlayerSet,
    };
    let EventSpec::Batch {
        event,
        per: BatchPer::Whole,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(
            event.as_ref(),
            EventSpec::Attack {
                attackers: Filter::CardType(CardType::Creature),
                by: Some(PlayerSet::All),
                defenders: AttackDefenders::Any,
            }
        )
    {
        return None;
    }
    let ir::Operation::Destroy {
        objects,
        regeneration: true,
    } = single_operation(body)?
    else {
        return None;
    };
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let [
        Filter::CardType(CardType::Creature),
        Filter::Not(subtype),
        Filter::Not(controlled),
        Filter::Condition(history),
        Filter::ControlledBy(PlayerSet::One(PlayerRef::EventSubject)),
        Filter::Not(tapped),
    ] = filters.as_slice()
    else {
        return None;
    };
    let (
        Filter::Subtype(subtype),
        Filter::AllOf(controlled),
        Condition::Not(history),
        Filter::Tapped,
    ) = (
        subtype.as_ref(),
        controlled.as_ref(),
        history.as_ref(),
        tapped.as_ref(),
    )
    else {
        return None;
    };
    if !matches!(
        controlled.as_slice(),
        [Filter::CardType(CardType::Creature), Filter::Not(ir_state)]
            if matches!(ir_state.as_ref(), Filter::State(ObjectState::ControlledSinceTurnBegan))
    ) || !matches!(
        super::counter_observers::combat_event_occurrence(history),
        Some(ObjectEvent::Attacks)
    ) {
        return None;
    }
    Some(crate::compiler_triggers::attack_declaration_destroy(
        super::target_move::permanent_subtype(subtype)?,
    ))
}

pub(super) fn labeled_defender_partition(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        AttackDefenders, BatchPer, EventSpec, Instruction, ObjectFilter as Filter, PlayerRef,
        PlayerSet,
    };
    if !unannounced(announcement) {
        return None;
    }
    let EventSpec::Batch {
        event,
        per: BatchPer::Whole,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    let EventSpec::Attack {
        attackers: Filter::AllOf(filters),
        by: None,
        defenders: AttackDefenders::Any,
    } = event.as_ref()
    else {
        return None;
    };
    if !matches!(
        filters.as_slice(),
        [
            Filter::CardType(CardType::Creature),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        ]
    ) {
        return None;
    }
    let [
        Instruction::ForEachPlayer {
            players,
            binding: defender,
            starting_with: None,
            in_chosen_direction: false,
            body: piles,
        },
        Instruction::ForEachObject {
            objects,
            binding: attacker,
            body: restrict,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let PlayerSet::Matching { binding, condition } = players else {
        return None;
    };
    if !matches!(condition.as_ref(), ir::Condition::PlayerIn {
        player: PlayerRef::Bound(scoped),
        players: PlayerSet::Scoped,
    } if scoped.0 == binding.0)
        || !defender_piles(piles, defender)
        || !matches!(
            objects.battlefield_filter()?,
            Filter::AllOf(filters) if matches!(filters.as_slice(),
                [Filter::CardType(CardType::Creature),
                 Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                 Filter::Attacking])
        )
        || !labeled_block_restrictions(restrict, attacker)
    {
        return None;
    }
    Some(crate::compiler_combat_partition::labeled_defender_partition())
}

fn defender_piles(body: &ir::Program, defender: &ir::LoopBinding) -> bool {
    use ir::{ObjectFilter as Filter, Operation, PlayerRef, PlayerSet};
    let Some(Operation::Piles {
        actor: PlayerSet::One(PlayerRef::Bound(divider)),
        objects,
        names,
        count: None,
        chooser: None,
    }) = single_operation(body)
    else {
        return false;
    };
    divider.0 == defender.0
        && names.as_slice() == ["Left", "Right"]
        && matches!(objects.battlefield_filter(), Some(Filter::AllOf(filters)) if matches!(
            filters.as_slice(),
            [Filter::CardType(CardType::Creature),
             Filter::ControlledBy(PlayerSet::One(PlayerRef::Bound(controller))),
             Filter::Not(flying)]
                if controller.0 == defender.0 && is_flying(flying)
        ))
}

fn labeled_block_restrictions(body: &ir::Program, attacker: &ir::LoopBinding) -> bool {
    use ir::{
        Change, EffectEvaluation, EffectSubjects, Instruction::Effect, ObjectAction,
        ObjectFilter as Filter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet, RuleChange,
    };
    let [
        Effect {
            operation:
                Operation::ChoosePile {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    from: None,
                    random: false,
                    names,
                    object: Some(ObjectRef::Bound(chosen)),
                    then: None,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Bound(restricted))),
                    changes,
                    duration: ir::Duration::EndOfCombat,
                    evaluation: EffectEvaluation::LiveObjects,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let [Change::Rule(RuleChange::Prohibit(ObjectAction::BeBlocked(Filter::Not(except))))] =
        changes.as_slice()
    else {
        return false;
    };
    chosen.0 == attacker.0
        && restricted.0 == attacker.0
        && names.as_slice() == ["Left", "Right"]
        && matches!(except.as_ref(), Filter::AnyOf(allowed) if matches!(
            allowed.as_slice(),
            [Filter::AllOf(matching_pile), Filter::AllOf(flyers)]
                if matches!(matching_pile.as_slice(),
                    [Filter::CardType(CardType::Creature), Filter::InPile(Some(ObjectRef::Bound(object)))]
                        if object.0 == attacker.0)
                && matches!(flyers.as_slice(), [Filter::CardType(CardType::Creature), flying] if is_flying(flying))
        ))
}

fn is_flying(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::HasKeyword(ir::Keyword::Flying))
}

pub(super) fn random_piles(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let ir::Operation::GameEffect {
        until: ir::Duration::EndOfTurn,
        effect,
    } = single_operation(body)?
    else {
        return None;
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect.as_ref()
    else {
        return None;
    };
    (unannounced(announcement)
        && family == "GameEffect"
        && form == "DefendingPlayersChooseCreaturesToDefendAttackersAtRandom"
        && operands.is_empty())
    .then(crate::compiler_combat_partition::random_block_assignment)
}

pub(in crate::compiler::oracle_grammar) fn control_blockers_until_combat_ends(
    ability: &ir::Ability,
) -> Option<Vec<Lowered>> {
    use ir::{
        Duration::EndOfCombat, EventSpec, Instruction::Effect, ObjectFilter as Filter, ObjectRef,
        ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    let ir::Ability::Spell { announcement, body } = without_presentation(ability) else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: ir::EffectSubjects::Players(One(AbilityController)),
                    evaluation: ir::EffectEvaluation::LiveObjects,
                    duration: EndOfCombat,
                    changes,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateTrigger {
                    event,
                    duration: EndOfCombat,
                    announcement,
                    body,
                    once: false,
                    intervening_if: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        changes.as_slice(),
        [ir::Change::PlayerRule(ir::PlayerRule::Decides(
            ir::GameDecision::WhichCreaturesBlock
        ))]
    ) || !unannounced(announcement)
        || !matches!(
            event.as_ref(),
            EventSpec::Object {
                event: ir::ObjectEvent::AttacksAndIsNotBlocked,
                objects: Filter::CardType(CardType::Creature),
            }
        )
        || !matches!(
            body.instructions.as_slice(),
            [
                Effect {
                    operation: Operation::SetTapped {
                        objects: ObjectSet::One(ObjectRef::EventSubject),
                        tapped: false
                    },
                    ..
                },
                Effect {
                    operation: Operation::Keyword {
                        actor: One(AbilityController),
                        action: ir::KeywordAction::RemoveFromCombat {
                            object: ObjectRef::EventSubject
                        },
                    },
                    ..
                },
            ]
        )
    {
        return None;
    }
    Some(vec![
        crate::compiler_combat_assignment::control_blockers(),
        crate::compiler_triggers::early_expansion::unblocked_attacker_removal(),
    ])
}

pub(in crate::compiler::oracle_grammar) fn untap_then_repeated_pump(
    ability: &ir::Ability,
) -> Option<Lowered> {
    use ir::{
        Duration::EndOfTurn, EventSpec, Expr::Constant, Instruction::Effect, ObjectEvent::Blocks,
        ObjectFilter as Filter, ObjectRef, Operation, PlayerRef::AbilityController, PlayerSet::One,
    };
    let ir::Ability::Spell { announcement, body } = without_presentation(ability) else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects,
                    tapped: false,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateTrigger {
                    event,
                    once: false,
                    duration: EndOfTurn,
                    announcement,
                    intervening_if: None,
                    body,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        event.as_ref(),
        EventSpec::Object {
            event: Blocks,
            objects: Filter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ObjectRef::EventSubject)),
        duration: EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
        changes,
    } = single_operation(body)?
    else {
        return None;
    };
    if !unannounced(announcement)
        || !matches!(
            changes.as_slice(),
            [ir::Change::Pump {
                power: Constant(0),
                toughness: Constant(1)
            }]
        )
    {
        return None;
    }
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let mut color = None;
    let mut creature = 0;
    let mut controlled = 0;
    for filter in filters {
        match filter {
            Filter::CardType(CardType::Creature) => creature += 1,
            Filter::ControlledBy(One(AbilityController)) => controlled += 1,
            Filter::Color(value) if color.is_none() => color = Some(super::color(value)?),
            _ => return None,
        }
    }
    if creature != 1 || controlled != 1 {
        return None;
    }
    let selector = crate::compiler_object_set::creature_selector(
        color,
        Some(crate::EffectRecipient::AbilityController),
    );
    Some(crate::compiler_schedule::plan::untap_then_repeated_block_pump(selector))
}
