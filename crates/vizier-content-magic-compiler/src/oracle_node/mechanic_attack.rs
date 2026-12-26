//! Attack triggers with linked token sets and other keyword abilities.

use super::amount::{Amount, keyword_number, triggered_scope};
use super::{
    NodeAbility, NodeBody, NodePart, Parameters, TYPE, bare, mana_only, mechanic, spec, triggered,
    with_captures,
};
use crate::oracle_node::{
    activation,
    context::{Lowered, Lowering, NodeCapability},
    frame::NodeActivated,
    group::scheduled_part,
};
use crate::{TriggerControllerScope, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, ValueType};

pub(super) fn myriad(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let mut node = triggered(
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source),
        Vec::new(),
        crate::compiler_myriad::attacking_copies(),
        Vec::new(),
        None,
    );
    let NodeAbility::Triggered(event) = &mut node else {
        unreachable!("attack")
    };
    event
        .body
        .tokens
        .push(crate::compiler_myriad::copy_substrate());
    let node = with_captures(node, &[crate::TriggerCapture::DefendingPlayer]);
    Ok(mechanic(
        Some("Myriad"),
        vec![
            NodePart::new(node, "keyword.myriad", "keyword.myriad"),
            scheduled_part(
                crate::TriggerStep::EndOfCombat,
                vizier_content_magic::captured_set_exile_program(),
            ),
        ],
    ))
}

/// Mobilize whose N the card defines: the tokens are counted as the attack
/// trigger resolves (rule 608.2h).
fn read_mobilize(lowering: &mut Lowering, number: Amount<'_>) -> Lowered<Program> {
    let mut scope = triggered_scope();
    let definition = scope.emitter.parameter(ValueType::Definition);
    let controller = scope.controller();
    let ability = scope.ability();
    let count = number.emit(lowering, &mut scope)?;
    let boundary = scope.emitter.register(ValueType::ScheduleBoundary);
    scope.emitter.push(Operation::ConstScheduleBoundary {
        out: boundary,
        value: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
    });
    scope.emitter.require(Capability::CreateTokenProposal);
    crate::oracle_node::operation::apply(
        &mut scope,
        ActionKind::AttackingTokenBatchWithDelayedSacrifice,
        vec![definition, controller, count, ability, boundary],
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(scope.emitter.finish(ProgramKind::TriggerResolution))
}

pub(super) fn mobilize(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let number = keyword_number(lowering, ability, parameters)?;
    let (program, id) = match number {
        Amount::Printed(count) => {
            if count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                let gap = NodeCapability::Slot("attacking token count");
                return Err(lowering.refuse(TYPE, ability, gap));
            }
            (
                vizier_content_magic::mobilize_program::program(i64::from(count)),
                "trigger.attacking_token_batch_delayed_sacrifice",
            )
        }
        Amount::Read(_) => (read_mobilize(lowering, number)?, "keyword.mobilize.read"),
    };
    let mut warrior = crate::compiler_token::creature_token(
        "Warrior Token",
        vec![crate::ManaColor::Red],
        &["Warrior"],
        1,
        1,
    );
    warrior.entry_mode = crate::TokenEntryMode::TappedAttacking;
    let mut trigger = spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    let mut node = triggered(trigger, Vec::new(), program, Vec::new(), None);
    let NodeAbility::Triggered(event) = &mut node else {
        unreachable!("attack")
    };
    event.body.tokens.push(warrior);
    let syntax = "trigger.attacking_token_batch_delayed_sacrifice";
    Ok(mechanic(
        Some("Mobilize"),
        vec![
            NodePart::new(node, syntax, id),
            scheduled_part(
                crate::TriggerStep::End,
                vizier_content_magic::mobilize_program::sacrifice_program(),
            ),
        ],
    ))
}

/// Each instance offers its own payment when its controller casts a spell.
pub(super) fn extort(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let mut trigger = spec(TriggerEventKind::SpellCast, TriggerSubject::Any);
    trigger.object_filter = Some(crate::TargetSpecPredicate::Spell);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::Fixed(crate::ManaCostExpr {
            symbols: vec![crate::ManaSymbol::Hybrid(
                crate::ManaKind::White,
                crate::ManaKind::Black,
            )],
        }),
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    let node = triggered(
        trigger,
        Vec::new(),
        crate::compiler_extort::drain_opponents(1, crate::AbilityKind::Triggered),
        Vec::new(),
        None,
    );
    Ok(mechanic(
        Some("Extort"),
        vec![NodePart::new(node, "keyword.extort", "keyword.extort")],
    ))
}

pub(super) fn reinforce(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let announced = matches!(parameters.amount, Some(ir::Expr::AnnouncedX));
    if announced
        && parameters.filter.is_none()
        && let Some(cost) = parameters.cost
    {
        return reinforce_announced(lowering, ability, cost);
    }
    let Parameters {
        cost: Some(cost),
        amount: Some(ir::Expr::Constant(amount)),
        filter: None,
    } = parameters
    else {
        let gap = if matches!(parameters.amount, Some(amount) if !matches!(amount, ir::Expr::Constant(_)))
        {
            NodeCapability::Engine("reinforce with a variable amount")
        } else {
            NodeCapability::Slot("reinforce parameters")
        };
        return Err(lowering.refuse(TYPE, ability, gap));
    };
    if *amount < 1 {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("reinforce amount")));
    }
    let mut activation = activation::empty();
    activation.mana_cost = Some(mana_only(lowering, ability, cost)?);
    activation.zones = Some(vec![crate::AbilityZone::Hand]);
    activation.source_disposition = crate::ActivationSourceDisposition::Discard;
    let mut body = NodeBody::from_program(super::combat::target_counters(
        *amount,
        ProgramKind::Resolution,
    ));
    body.targets.push(crate::ability_spec::one(
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
    ));
    let node = NodeAbility::Activated(NodeActivated {
        activation,
        body,
        mana_ability: false,
        keyword: None,
        equip: false,
    });
    Ok(mechanic(
        Some("Reinforce"),
        vec![NodePart::new(
            node,
            "keyword.reinforce_mana",
            "keyword.reinforce",
        )],
    ))
}

/// The activation of the ordinary frame, moved to the hand.
fn reinforce_announced(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: &ir::Cost,
) -> Lowered<NodeAbility> {
    let NodeAbility::Activated(mut node) = crate::oracle_node::reinforce_x::lower(lowering, cost)?
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("reinforce parameters")));
    };
    node.activation.zones = Some(vec![crate::AbilityZone::Hand]);
    node.activation.source_disposition = crate::ActivationSourceDisposition::Discard;
    Ok(mechanic(
        Some("Reinforce"),
        vec![NodePart::new(
            NodeAbility::Activated(node),
            "keyword.reinforce_mana",
            "keyword.reinforce",
        )],
    ))
}

/// All other attacking creatures qualify, including teammates' attackers.
pub(super) fn battle_cry(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    bare(lowering, ability, parameters)?;
    let duration = crate::EffectDuration::UntilEndOfTurn;
    let program = crate::compiler_continuous_effect::combat_set_pump(
        &[
            crate::NumberExpr::Constant(1),
            crate::NumberExpr::Constant(0),
        ],
        &crate::MagicCharacteristicSetSelection {
            color: None,
            attacking: true,
            blocking: false,
            exclude_source: true,
            selector: None,
            relation: crate::MagicCharacteristicSetRelation::Any,
        },
        false,
        duration.clone(),
        ProgramKind::TriggerResolution,
    );
    let node = triggered(
        spec(TriggerEventKind::AttackersDeclared, TriggerSubject::Source),
        Vec::new(),
        program,
        vec![crate::compiler_continuous_effect::captured_power_toughness_contribution()],
        None,
    );
    let id = "keyword.attack_other_power";
    let mut part = NodePart::new(node, id, id);
    part.duration = Some(duration);
    Ok(mechanic(Some("Battle cry"), vec![part]))
}
