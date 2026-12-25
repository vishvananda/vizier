//! Rampage grants a source-bound blocked trigger (rule 702.23a).
use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{NodeAbility, NodeBody, NodeTriggered};
use super::group::{GroupKind, NodeGroup, NodePart, PartRole};
use super::mechanic::Parameters;
use super::static_ability::{NodeStatic, NodeStaticContribution};
use super::trigger::{self, NodeTrigger};
use crate::{
    EffectDuration, PermanentType, StaticControllerScope, StaticObjectRelation,
    StaticPermanentSelector, TriggerEventKind, TriggerSubject,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Some(ir::Expr::Constant(amount)) = parameters.amount else {
        return Err(lowering.refuse(
            "Mechanic::Rampage",
            ability,
            NodeCapability::Slot("rampage amount"),
        ));
    };
    if *amount <= 0
        || parameters.cost.is_some()
        || parameters.filter.is_some()
        || !lowering.source_creature
    {
        return Err(lowering.refuse(
            "Mechanic::Rampage",
            ability,
            NodeCapability::Slot("rampage declaration"),
        ));
    }
    let selector = StaticPermanentSelector {
        permanent_types: vec![PermanentType::Creature],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Source,
        predicate: None,
    };
    let grant = NodeAbility::Static(NodeStatic {
        contribution: Some(NodeStaticContribution {
            value: None,
            material: None,
            selector,
            condition: None,
            keywords: Vec::new(),
            keyword_only: false,
        }),
        effects: Vec::new(),
        program: super::attachment::grant_program(0),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    });
    let mut printed = NodePart::new(grant, "keyword.rampage", "keyword.rampage");
    printed.role = PartRole::RampageGrant;
    Ok(group(printed, *amount))
}

fn group(printed: NodePart, amount: i64) -> NodeAbility {
    let mut body =
        NodeBody::from_program(crate::compiler_continuous_effect::rampage_pump_resolution(
            amount,
            EffectDuration::UntilEndOfTurn,
        ));
    body.continuous = vec![crate::compiler_continuous_effect::source_pump_contribution()];
    let blocked = NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: NodeTrigger {
            spec: trigger::spec(TriggerEventKind::BecomesBlocked, TriggerSubject::Source),
            alternatives: Vec::new(),
            captures: None,
            optional_resolution: false,
            reads_source: true,
            damage_subject: None,
            attacker_is_active: false,
        },
        body,
        zones: None,
    }));
    let mut companion = NodePart::new(blocked, "trigger.rampage", "trigger.rampage");
    companion.role = PartRole::RampageCompanion;
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Rampage",
        listed: false,
        declaration: None,
        parts: vec![printed, companion],
        catalog: None,
    }))
}

/// Lock the chosen creature once for both contributions. The granted
/// ability's ordinal is supplied when the printed group is assembled.
pub(super) fn temporary(
    lowering: &mut Lowering,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered<NodeAbility>> {
    use crate::compiler_continuous_effect as effect;
    let (amount, only_if_absent) = temporary_grant(&body.instructions)?;
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    if !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !matches!(&target.kind,ir::TargetKind::Object(domain) if *domain == ir::ObjectDomain::permanent())
        || target.distribute.is_some()
        || target.players.is_some()
    {
        return None;
    }
    let mut scope = super::bindings::Scope::default();
    Some(
        super::targets::lower_announcement(lowering, &mut scope, announcement, false).map(
            |targets| {
                let mut body = NodeBody::from_program(effect::target_resolution(
                    EffectDuration::UntilEndOfTurn,
                ));
                body.targets = targets;
                body.keywords.push(crate::GrantedKeyword::FirstStrike);
                body.continuous
                    .push(effect::constant_keyword_contribution_for_capture(
                        crate::GrantedKeyword::FirstStrike,
                        crate::compiler_continuous_captures::target_effect_captures()[0],
                    ));
                let mut grant = NodePart::new(
                    NodeAbility::Spell(body),
                    "spell.grant_first_strike_and_rampage_eot",
                    "continuous.grant_first_strike_and_rampage_until_end_of_turn",
                );
                grant.role = PartRole::TargetGrant { only_if_absent };
                group(grant, amount)
            },
        ),
    )
}

pub(crate) fn temporary_target_changes(operation: &ir::Operation) -> Option<&[ir::Change]> {
    use ir::{Duration, EffectEvaluation, EffectSubjects, ObjectRef, Operation};
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration: Duration::EndOfTurn,
        evaluation: EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    matches!(
        objects,
        ir::ObjectSet::One(ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        })
    )
    .then_some(changes.as_slice())
}

/// Bind a guarded grant only when the test and both changes refer to
/// the same target. The contribution itself checks the keyword family.
pub(crate) fn temporary_grant(instructions: &[ir::Instruction]) -> Option<(i64, bool)> {
    use ir::{Ability, Change, Condition, Expr, Instruction, ObjectFilter as Filter, ObjectRef};
    let (ability, only_if_absent) = match instructions {
        [Instruction::Effect { operation, .. }] => {
            let [
                Change::GrantKeyword(ir::Keyword::FirstStrike),
                Change::GrantAbility(ability),
            ] = temporary_target_changes(operation)?
            else {
                return None;
            };
            (ability.as_ref(), false)
        }
        [
            Instruction::Effect {
                operation: first, ..
            },
            Instruction::Effect {
                operation: second, ..
            },
        ] if matches!(
            temporary_target_changes(first)?,
            [Change::GrantKeyword(ir::Keyword::FirstStrike)]
        ) =>
        {
            (rampage_grant(second)?, false)
        }
        [
            Instruction::Effect {
                operation: first, ..
            },
            Instruction::If {
                condition:
                    Condition::ObjectMatches {
                        object:
                            ObjectRef::Target {
                                slot: ir::TargetSlot(0),
                                index: 0,
                            },
                        filter: Filter::Not(filter),
                    },
                then,
                otherwise,
            },
        ] if matches!(
            temporary_target_changes(first)?,
            [Change::GrantKeyword(ir::Keyword::FirstStrike)]
        ) && matches!(
            filter.as_ref(),
            Filter::HasKeywordFamily(ir::KeywordFamily::Rampage)
        ) && otherwise.instructions.is_empty() =>
        {
            let [Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
                return None;
            };
            (rampage_grant(operation)?, true)
        }
        _ => return None,
    };
    let Ability::Mechanic {
        mechanic: ir::Mechanic::Rampage,
        amount: Some(Expr::Constant(amount)),
        cost: None,
        filter: None,
    } = ability
    else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    Some((*amount, only_if_absent))
}
fn rampage_grant(operation: &ir::Operation) -> Option<&ir::Ability> {
    let [ir::Change::GrantAbility(ability)] = temporary_target_changes(operation)? else {
        return None;
    };
    Some(ability)
}
