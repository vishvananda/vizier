//! Attractions (rules 701.51, 701.52, 702.159 and 717).
//!
//! "Visit — ..." is a triggered ability of the Attraction. It triggers when a
//! roll to visit shows one of the lit numbers of the card in the match. "Open
//! an Attraction" puts the top card of the Attraction deck of a player onto
//! the battlefield.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{CardDeckRestriction, TriggerEventKind, TriggerSubject};
use vizier_rules::{ActionKind, ProgramKind};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{NodeAbility, NodeTriggered, lower_ability};
use super::{NodeBody, NodeTrigger};

/// The instructions of an ability that a rule triggers, such as a dungeon
/// room or a visit ability: a resolution with no casting or payment frame.
pub(super) fn resolution_only(lowering: &mut Lowering, body: &ir::Ability) -> Lowered<NodeBody> {
    let lowered = lower_ability(lowering, body)?;
    let unsupported = NodeCapability::Slot("room resolution");
    let NodeAbility::Spell(mut body_node) = lowered else {
        return Err(lowering.refuse("Ability", body, unsupported));
    };
    if body_node.program.kind != ProgramKind::Resolution
        || !body_node.additional_costs.is_empty()
        || body_node.target_count_cost_increase.is_some()
        || body_node.cast_spell.is_some()
        || body_node.spell_payment.is_some()
        || body_node.damage_payment.is_some()
        || body_node.payment_capture.is_some()
        || body_node.payment.is_some()
        || body_node.payment_branches.is_some()
        || body_node.modes.is_some()
        || body_node.optional_resolution
        || body_node.controller_sacrifice.is_some()
        || body_node.scheduled.is_some()
        || !body_node.emblem.is_empty()
        || body_node.effect_body.is_some()
    {
        return Err(lowering.refuse("Ability", body, unsupported));
    }
    body_node.program.kind = ProgramKind::TriggerResolution;
    Ok(body_node)
}

/// "Visit — BODY".
pub(super) fn visit(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    body: &ir::Ability,
    prize: Option<&ir::Ability>,
) -> Lowered<NodeAbility> {
    if prize.is_some() {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("no prize of an Attraction"),
        ));
    }
    let body = lowering.field("body", |lowering| resolution_only(lowering, body))?;
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        vizier_content_magic::TriggerControllerScope::SourceController,
        vizier_content_magic::SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::AttractionVisited;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    Ok(NodeAbility::Triggered(Box::new(NodeTriggered {
        trigger: NodeTrigger::single(trigger, false),
        body,
        condition: None,
        zones: None,
    })))
}

/// "Open an Attraction", once for each counted time.
pub(super) fn open(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::KeywordAction,
    actor: &ir::PlayerSet,
    times: Option<&ir::Expr>,
) -> Lowered<()> {
    let times = match times {
        None => 1_i64,
        Some(ir::Expr::Constant(times)) if (1..=8).contains(times) => i64::from(*times),
        Some(_) => {
            return Err(lowering.refuse(
                "KeywordAction",
                action,
                NodeCapability::Slot("counted opening of Attractions"),
            ));
        }
    };
    let player = super::keyword_action::single_actor(lowering, scope, actor)?;
    let count = scope.emitter.constant(times);
    super::operation::apply(scope, ActionKind::OpenAttraction, vec![player, count], 8);
    Ok(())
}

/// An Attraction needs the lit numbers of its printings, and only an
/// Attraction has a visit ability.
pub(crate) fn check(card: &crate::CompiledCard) -> Result<(), &'static str> {
    let visits = card.abilities.iter().any(|ability| {
        ability
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == TriggerEventKind::AttractionVisited)
    });
    let lit = card
        .card
        .deck_restrictions
        .iter()
        .any(|rule| matches!(rule, CardDeckRestriction::AttractionLights(_)));
    if visits && !lit {
        return Err("attraction visit without the lit numbers of the printing [engine:attraction]");
    }
    Ok(())
}
