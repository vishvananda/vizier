//! A replacement that runs a body in place of an event (rule 614.1a).

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{DamageChange, DrawRule, DrawRuleStep, ProtectedPlayers, RestrictionKind};

use super::{Lowered, Lowering, NodeAbility, NodeCapability};
use crate::oracle_node::bindings::EventAmount;
use crate::oracle_node::context::Refused;
use crate::oracle_node::{NodeBody, NodeStatic, mechanic_cast, players};

/// "If you would lose the game, instead ...".
pub(super) fn lose_game(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !players::is_controller(recipients) {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement of another player's loss"),
        ));
    }
    let Some((first, rest)) = body.instructions.split_first() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no event body beside the replaced event"),
        ));
    };
    if !matches!(super::modification(first), Some(ir::EventChange::Cancel)) {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no event body beside the replaced event"),
        ));
    }
    let lowered = lower(lowering, rest, EventAmount::Unavailable)?;
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program: mechanic_cast::restriction(RestrictionKind::ReplaceGameLossWithBody, &[]),
        grant: None,
        additional_costs: Vec::new(),
        event_body: Some(Box::new(lowered)),
    }))
}

/// "If damage would be dealt to ..., prevent that damage and ...": the rule
/// prevents all of it, and the rest of the text reads either what was
/// prevented (rule 615.5) or "that many", the damage (rule 615.12).
pub(super) fn prevented_damage(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    prevention: &ir::Instruction,
    rest: &[ir::Instruction],
) -> Lowered<NodeAbility> {
    let ir::Instruction::Effect { result, .. } = prevention else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no damage rule for this event"),
        ));
    };
    let rest = ir::Program {
        instructions: rest.to_vec(),
    };
    let mut read = ReadsDamage::default();
    rest.walk(&mut read);
    let (change, amount) = if read.0 {
        (
            DamageChange::PreventAllForBodyOfDamage,
            EventAmount::Counted,
        )
    } else {
        (
            DamageChange::PreventAllForBody,
            EventAmount::Prevented {
                result: result.0,
                read: None,
            },
        )
    };
    let lowered = lower(lowering, &rest.instructions, amount)?;
    let rule = super::damage_rule::lower(lowering, event, change, None)?;
    let NodeAbility::Static(mut node) = rule else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no damage rule for this event"),
        ));
    };
    node.event_body = Some(Box::new(lowered));
    Ok(NodeAbility::Static(node))
}

/// Whether a body reads "that many", the damage itself. "For each damage
/// prevented this way" names the prevention instead.
#[derive(Default)]
struct ReadsDamage(bool);

impl Visitor for ReadsDamage {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.0 |= matches!(expr, ir::Expr::EventAmount);
        true
    }
}

/// "If ... would draw a card, instead you create ...": the draw rule runs the
/// rest of the text as an event body. The body resolves after the whole draw
/// instruction, so it may only create tokens or gain life, which no later
/// draw or discard of that instruction can tell from an immediate step. Every
/// other body keeps the refusal of the short draw bodies.
pub(super) fn in_place_of_draw(
    lowering: &mut Lowering,
    players: ProtectedPlayers,
    except_first: bool,
    body: &ir::Program,
    refusal: Refused,
) -> Lowered<NodeAbility> {
    let Some((first, rest)) = body.instructions.split_first() else {
        return Err(refusal);
    };
    let unseen = |instruction: &ir::Instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::CreateTokens { .. } | ir::Operation::GainLife { .. },
                ..
            }
        )
    };
    if !matches!(super::modification(first), Some(ir::EventChange::Cancel))
        || rest.is_empty()
        || !rest.iter().all(unseen)
    {
        return Err(refusal);
    }
    let lowered = lower(lowering, rest, EventAmount::Unavailable)?;
    let rule = DrawRule {
        players,
        optional: false,
        except_first_in_draw_step: except_first,
        steps: vec![DrawRuleStep::EventBody],
    };
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program: mechanic_cast::restriction(RestrictionKind::ReplaceDraw, &rule.operands()),
        grant: None,
        additional_costs: Vec::new(),
        event_body: Some(Box::new(lowered)),
    }))
}

/// The body after the replaced event. A body that asks for a target, a
/// payment or a mode, or that leaves anything behind for the catalog, has no
/// owner.
fn lower(
    lowering: &mut Lowering,
    instructions: &[ir::Instruction],
    amount: EventAmount,
) -> Lowered<NodeBody> {
    let rest = ir::Program {
        instructions: instructions.to_vec(),
    };
    let lowered = lowering.field("body", |lowering| {
        crate::oracle_node::frame::replaced_event::lower(lowering, &rest, amount)
    })?;
    let plain = NodeBody {
        keyword_actions: lowered.keyword_actions.clone(),
        tokens: lowered.tokens.clone(),
        event_amount_read: lowered.event_amount_read,
        ..NodeBody::from_program(lowered.program.clone())
    };
    if lowered != plain {
        return Err(lowering.refuse(
            "Program",
            &rest,
            NodeCapability::Engine("no event body of this shape"),
        ));
    }
    Ok(lowered)
}
