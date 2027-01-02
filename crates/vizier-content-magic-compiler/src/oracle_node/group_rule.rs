//! Rules on a described group of permanents and on the attached object. Each
//! printed restriction or requirement is a contribution of its own, beside
//! any other change of the same ability (rules 508.1c, 508.1d, 509.1b,
//! 509.1c, 510.1a, 602.5 and 611.3a).
//!
//! The engine asks each contribution's selector when it applies the rule, so
//! a permanent that enters later is affected and one that stops matching is
//! not.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{PermanentType, StaticOperation, decode_static_operations};
use vizier_rules::{ObjectPredicate, Operation, Program, ProgramKind, ProhibitedAct};

use super::super::{
    NodeAbility,
    group::{self, PartRole, part},
};
use super::{
    Affected, Change, Emitter, Lowered, Lowering, NodeStatic, Rule, StaticObjectRelation,
    StaticPermanentSelector, combine, composition, selected_contribution,
};

/// One contribution of the ability, in the order of the printed text.
pub(super) enum Step<'a> {
    /// A rule, as the program that the engine reads it from.
    Rule(Program),
    /// The power and keyword changes printed together.
    Characteristics(&'a [Change]),
    /// Changes of the attached object, or a counted change of a group,
    /// lowered as they are when they stand alone.
    Alone(&'a [Change]),
}

/// The contributions of an ability that states a rule beside other changes.
/// `None` leaves the changes to their other owners.
pub(super) fn plan<'a>(
    selector: &StaticPermanentSelector,
    changes: &'a [Change],
) -> Option<Vec<Step<'a>>> {
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        return attached_plan(changes);
    }
    if !describes_group(selector.object_relation)
        || !changes
            .iter()
            .any(|change| matches!(change, Change::Rule(_) | Change::BlockedBy(_)))
    {
        return None;
    }
    // "Except by three or more creatures" is written as two rules. Only
    // creatures block (rule 509.1a), so the minimum states both.
    let minimum = changes
        .iter()
        .any(|change| matches!(change, Change::Rule(Rule::AtLeastThreeBlockers)));
    changes
        .chunk_by(|first, second| {
            !matches!(first, Change::Rule(_) | Change::BlockedBy(_))
                && !matches!(second, Change::Rule(_) | Change::BlockedBy(_))
        })
        .filter(|run| !(minimum && matches!(run, [Change::Rule(Rule::BlockersMustBeCreatures)])))
        .map(|run| match run {
            [Change::Rule(rule)] => restriction(*rule).map(Step::Rule),
            [Change::BlockedBy(program)] => Some(Step::Rule((**program).clone())),
            run => {
                let only = |counted: bool| {
                    run.iter().all(|change| match change {
                        Change::Keyword(_) => true,
                        Change::Pump(..) => !counted,
                        Change::CountPump(..) => counted,
                        Change::CountBase(_)
                        | Change::ManaValueBase
                        | Change::CounterBase(_)
                        | Change::RemoveKeyword(..)
                        | Change::Rule(..)
                        | Change::ExemptProtection(..)
                        | Change::ProtectionMulticolored
                        | Change::Characteristic(_)
                        | Change::Grant(..)
                        | Change::Subtypes(..)
                        | Change::EntryColor
                        | Change::SecondLandType
                        | Change::EntryLandType
                        | Change::Colors(_)
                        | Change::Replace(_)
                        | Change::Gain(_)
                        | Change::Control(_)
                        | Change::BlockedBy(_) => false,
                    })
                };
                if only(false) {
                    Some(Step::Characteristics(run))
                } else {
                    // A counted change has its own owner, as it does alone.
                    only(true).then_some(Step::Alone(run))
                }
            }
        })
        .collect()
}

/// A rule or a control change of the attached object is a contribution of
/// its own. The changes between two of them keep their common owner.
fn attached_plan(changes: &[Change]) -> Option<Vec<Step<'_>>> {
    let alone = |change: &Change| {
        matches!(
            change,
            Change::Rule(_) | Change::BlockedBy(_) | Change::Control(_)
        )
    };
    let runs: Vec<&[Change]> = changes
        .chunk_by(|first, second| !alone(first) && !alone(second))
        .collect();
    // Each grant takes its companion from the ability's ordinal, so only one
    // contribution can grant. "Can block only creatures with flying" is held
    // as a grant.
    let grants = runs
        .iter()
        .filter(|run| {
            run.iter().any(|change| {
                matches!(
                    change,
                    Change::Grant(_) | Change::Rule(Rule::CanBlockOnlyFlying)
                )
            })
        })
        .count();
    (runs.len() > 1 && grants <= 1 && changes.iter().any(alone))
        .then(|| runs.into_iter().map(Step::Alone).gather())
}

/// The contribution of each step, in the order of the printed text.
pub(super) fn contributions(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    selector: &StaticPermanentSelector,
    steps: Vec<Step<'_>>,
) -> Lowered<Vec<NodeStatic>> {
    let mut nodes = Vec::with_capacity(steps.len());
    for step in steps {
        nodes.push(match step {
            Step::Rule(program) => {
                selected_contribution(selector.clone(), program, Vec::new(), false)
            }
            Step::Characteristics(changes) => {
                composition::selected(lowering, ability, selector.clone(), changes)?
            }
            Step::Alone(changes) => {
                let affected = Affected::Selector(Box::new(selector.clone()));
                combine(lowering, ability, affected, changes)?
            }
        });
    }
    Ok(nodes)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    selector: &StaticPermanentSelector,
    steps: Vec<Step<'_>>,
) -> Lowered<NodeAbility> {
    let mut nodes = contributions(lowering, ability, selector, steps)?;
    // A guard can only hold one contribution, so one rule stays one ability.
    if nodes.len() == 1
        && let Some(node) = nodes.pop()
    {
        return Ok(NodeAbility::Static(node));
    }
    Ok(group::printed_parts(
        nodes
            .into_iter()
            .map(|node| part(NodeAbility::Static(node), PartRole::Printed))
            .gather(),
    ))
}

/// Whether `node` is one rule that takes a guard on its contribution: a rule
/// on a described group, whose every reader asks the guard.
pub(in crate::oracle_node) fn asks_guard(node: &NodeStatic) -> bool {
    let Some(contribution) = node.contribution.as_ref() else {
        return false;
    };
    let Ok(operations) = decode_static_operations(&node.program) else {
        return false;
    };
    let [operation] = operations.as_slice() else {
        return false;
    };
    // The engine asks the guard of the defender exception on each attacker,
    // so this one rule also takes a guard on its source or its host.
    let relation = contribution.selector.object_relation;
    let single = matches!(
        relation,
        StaticObjectRelation::Source | StaticObjectRelation::AttachedToSource
    ) && *operation == StaticOperation::CanAttackAsThoughNoDefender;
    (single || describes_group(relation)) && vizier_content_magic::asks_guard_where_read(operation)
}

/// Whether the selector describes permanents by their properties, apart from
/// an attachment, a pairing or a card outside the battlefield.
pub(super) fn describes_group(relation: StaticObjectRelation) -> bool {
    match relation {
        StaticObjectRelation::Any
        | StaticObjectRelation::OtherThanSource
        | StaticObjectRelation::Token
        | StaticObjectRelation::OtherTokenThanSource
        | StaticObjectRelation::Nontoken
        | StaticObjectRelation::OtherNontokenThanSource
        | StaticObjectRelation::ChosenCreatureType
        | StaticObjectRelation::ChosenColor
        | StaticObjectRelation::EnchantedByAnyAura
        | StaticObjectRelation::EquippedByAnyEquipment => true,
        StaticObjectRelation::Source
        | StaticObjectRelation::AttachedToSource
        | StaticObjectRelation::PairedWithSource
        | StaticObjectRelation::ChosenObject
        | StaticObjectRelation::SpellsCastBySourceController(_)
        | StaticObjectRelation::CardsInSourceControllerGraveyard
        | StaticObjectRelation::InZones(_) => false,
    }
}

/// The program for a rule that the engine evaluates on each selected object,
/// or `None` when no reader asks the rule of a selected object.
fn restriction(rule: Rule) -> Option<Program> {
    if rule == Rule::CanBlockOnlyFlying {
        // The described block rule holds it: each creature with no flying
        // cannot be blocked by the selected creatures (rule 509.1b).
        let flying = ObjectPredicate::Keyword(crate::GrantedKeyword::Flying.runtime_tag());
        let mut program = Emitter::default();
        program.push(Operation::EmitProhibition {
            act: ProhibitedAct::BlockByAffected,
            predicate: Some(ObjectPredicate::Not(Box::new(flying))),
            inputs: Vec::new(),
        });
        return Some(program.finish(ProgramKind::ContinuousContribution));
    }
    if rule == Rule::MustBeBlockedByAllAble {
        // The described requirement holds it: the selected creatures are
        // the attackers, and each creature must block them (rule 509.1c).
        let creature = ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
        let mut program = Emitter::default();
        program.push(Operation::EmitProhibition {
            act: ProhibitedAct::RequireBlockBy { each: true },
            predicate: Some(creature),
            inputs: Vec::new(),
        });
        return Some(program.finish(ProgramKind::ContinuousContribution));
    }
    let emitted = match rule {
        Rule::AttacksEachCombat
        | Rule::BlocksEachCombat
        | Rule::Goaded
        | Rule::CantAttack
        | Rule::CantAttackController
        | Rule::CantAttackControllerOrPlaneswalkers
        | Rule::CantAttackControllerUnlessPaid { .. }
        | Rule::CantBlockControllersCreaturesUnlessPaid { .. }
        | Rule::CantBlock
        | Rule::CantBeBlockedByMoreThanOne
        | Rule::CantActivateAbilities
        | Rule::Prohibit(..)
        | Rule::AttackDespiteDefender
        | Rule::CombatDamageUsingToughness
        | Rule::AdditionalBlockCapacity(..)
        | Rule::AtLeastThreeBlockers
        | Rule::BlockedOnlyByAll
        | Rule::MayAssignAsUnblocked
        | Rule::CantAttackUnlessControllerPays(..)
        | Rule::CantBlockUnlessControllerPays(..)
        | Rule::TargetingByColor(..) => rule,
        // The reader's power bound is inclusive, so its minimum covers every
        // blocker.
        Rule::CantBeBlocked => Rule::CantBeBlockedByPowerAtLeast(i64::MIN),
        // These have no emitted form. The selected effect builder holds them.
        Rule::TargetingBySpell | Rule::TargetingByAbilityOf(..) => {
            let effect = rule.attached_effect()?;
            return Some(
                crate::compiler_static_selected::static_selected_permanent_effects_program(&[
                    effect,
                ]),
            );
        }
        Rule::LandwalkDoesNotApply
        | Rule::DoesNotUntap
        | Rule::MayChooseNotToUntap
        | Rule::AttacksAttachedController
        | Rule::MustBeBlockedByAllFlying
        | Rule::MustBeBlockedByAllAble
        | Rule::MustBeBlockedIfAble
        | Rule::CantBeBlockedByWalls
        | Rule::BlockableOnlyByWalls
        | Rule::BlockableOnlyByWallsOrFlying
        | Rule::BlockableOnlyByArtifactOrColor(..)
        | Rule::CantBeBlockedByKeyword(..)
        | Rule::CantBeBlockedByArtifactCreatures
        | Rule::CantBeBlockedByColor(..)
        | Rule::CantBeBlockedByPowerAtLeast(..)
        | Rule::CantBeBlockedByPowerAtMost(..)
        | Rule::BlockersMustBeCreatures
        | Rule::CantBlockSource
        | Rule::CantBlockPowerAtLeast(..)
        | Rule::CantBlockColorPowerAtLeast(..)
        | Rule::CanBlockOnlyFlying
        | Rule::TapPowerBonus { .. }
        | Rule::UnlimitedBlockCapacity
        | Rule::BlockCapacityPerEquipment
        | Rule::CantAttackUnlessDefenderControls(..)
        | Rule::CantAttackUntappedDefender(..)
        | Rule::CantAttackOwner
        | Rule::CantAttackOwnerOrPlaneswalkers
        | Rule::CantAttackPlayerItAttacked
        | Rule::CantBlockPowerUnlessPaid(..)
        | Rule::AttacksAlone
        | Rule::IgnoreSummoningSickness
        | Rule::CantGainControlByOthers
        | Rule::AuraAttachment { .. }
        | Rule::Participation(..)
        | Rule::Uncounterable
        | Rule::Uncopiable => return None,
    };
    let mut program = Emitter::default();
    emitted.emit(&mut program);
    Some(program.finish(ProgramKind::ContinuousContribution))
}
