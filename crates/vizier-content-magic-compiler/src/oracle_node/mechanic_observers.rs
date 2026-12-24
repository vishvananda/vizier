//! Attack and block observations (508.3, 509.3). Each instance binds
//! its own defending player and evaluates its condition when it triggers.
use super::amount::{Amount, keyword_number, triggered_scope};
use super::{
    NodeAbility, NodePart, Parameters, TYPE, bare, constant_amount, mechanic, spec, triggered,
    with_captures,
};
use crate::oracle_node::{
    context::{Lowered, Lowering, NodeCapability},
    emit::Emitter,
};
use crate::{TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::ir;
use vizier_rules::ProgramKind;

fn attack() -> crate::TriggerSpec {
    spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source)
}

fn observer(
    keyword: &'static str,
    id: &'static str,
    trigger: crate::TriggerSpec,
    program: vizier_rules::Program,
) -> NodeAbility {
    let node = triggered(trigger, vec![], program, vec![], None);
    mechanic(Some(keyword), vec![NodePart::new(node, id, id)])
}

/// Both comparisons use the attack event. No comparison is repeated when
/// the counter is placed.
pub(super) fn counter(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
    keyword: &'static str,
    id: &'static str,
    subject: TriggerSubject,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let trigger = spec(TriggerEventKind::AttackersDeclared, subject);
    Ok(observer(
        keyword,
        id,
        trigger,
        super::combat::source_counter(ProgramKind::TriggerResolution),
    ))
}

pub(super) fn provoke(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let target = crate::ability_spec::one(crate::TargetSpecPredicate::DefendingPlayerCreature);
    let mut node = triggered(
        attack(),
        vec![target],
        vizier_content_magic::provoke::resolution_program(),
        vec![],
        None,
    );
    if let NodeAbility::Triggered(triggered) = &mut node {
        triggered
            .body
            .continuous
            .push(vizier_content_magic::provoke::contribution_program());
    }
    let node = super::optional_resolution(with_captures(node, &[TriggerCapture::DefendingPlayer]));
    Ok(mechanic(
        Some("Provoke"),
        vec![NodePart::new(node, "keyword.provoke", "keyword.provoke")],
    ))
}

pub(super) fn firebending(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    use crate::compiler_firebending::ManaAmount;
    let source_power = matches!(
        parameters,
        Parameters {
            cost: None,
            amount: Some(ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Source,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown,
            }),
            filter: None,
        }
    );
    let number = if source_power {
        None
    } else {
        Some(keyword_number(lowering, ability, parameters)?)
    };
    let mut trigger = attack();
    trigger.controller_scope = TriggerControllerScope::SourceController;
    let (program, id) = match number {
        None => (
            crate::compiler_firebending::lower(crate::ManaColor::Red, ManaAmount::SourcePower),
            "keyword.firebending",
        ),
        Some(Amount::Printed(value)) => (
            crate::compiler_firebending::lower(crate::ManaColor::Red, ManaAmount::Constant(value)),
            "keyword.firebending",
        ),
        Some(number @ Amount::Read(_)) => (
            read_firebending(lowering, number)?,
            "keyword.firebending.read",
        ),
    };
    let node = triggered(trigger, vec![], program, vec![], None);
    Ok(mechanic(
        Some("Firebending"),
        vec![NodePart::new(node, "keyword.firebending", id)],
    ))
}

/// Firebending whose N the card defines: the mana is counted as the attack
/// trigger resolves (rules 608.2h and 702.189).
fn read_firebending(lowering: &mut Lowering, number: Amount<'_>) -> Lowered<vizier_rules::Program> {
    let mut scope = triggered_scope();
    let player = scope.controller();
    let resource = scope.emitter.constant(crate::ManaColor::Red as i64);
    let amount = number.emit(lowering, &mut scope)?;
    crate::oracle_node::operation::apply(
        &mut scope,
        vizier_rules::ActionKind::ProducePhaseMana,
        vec![player, resource, amount],
        1,
    );
    Ok(scope.emitter.finish(ProgramKind::TriggerResolution))
}

pub(super) fn afflict(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = constant_amount(lowering, ability, parameters)?;
    let trigger = spec(TriggerEventKind::BecomesBlocked, TriggerSubject::Source);
    let program = crate::compiler_effects::player_effect_trigger(
        -i64::from(amount),
        false,
        vizier_rules::ProposalKind::LifeChange,
    );
    let node = triggered(trigger, vec![], program, vec![], None);
    let node = with_captures(node, &[TriggerCapture::DefendingPlayer]);
    let id = "keyword.blocked_defender_life_loss";
    Ok(mechanic(Some("Afflict"), vec![NodePart::new(node, id, id)]))
}

pub(super) fn annihilator(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let amount = constant_amount(lowering, ability, parameters)?;
    let minimum = u16::try_from(amount)
        .map_err(|_| lowering.refuse(TYPE, ability, NodeCapability::Slot("sacrifice count")))?;
    let mut trigger = attack();
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.resolution_sacrifice = Some(crate::ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate: crate::TargetSpecPredicate::Permanent,
        controller: crate::TriggerPlayer::DefendingPlayer,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source: false,
        source_only: false,
        minimum,
        effect_on: crate::ResolutionSacrificeOutcome::Always,
    });
    Ok(observer(
        "Annihilator",
        "keyword.annihilator",
        trigger,
        Emitter::default().finish(ProgramKind::TriggerResolution),
    ))
}
