//! A replacement that runs a body in place of an event (rule 614.1a).

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, VisitorMut, Walk, WalkMut};
use vizier_rules::{
    ActionKind, Capability, DamageChange, DrawRule, DrawRuleStep, DurationKind, Operation,
    ProtectedPlayers, RestrictionKind, ValueType,
};

use super::{Lowered, Lowering, NodeAbility, NodeCapability, draw_rule};
use crate::gather::Gather as _;
use crate::oracle_node::bindings::{EventAmount, Extent, Scope};
use crate::oracle_node::context::{Refused, RiderTarget};
use crate::oracle_node::{NodeBody, NodeStatic, mechanic_cast, players};

/// "If you would lose the game, instead ...".
pub(super) fn lose_game(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let lowered = loss_body(lowering, event, recipients, body)?;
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

/// The effect and the static rule replace the same event. Both run all
/// instructions after cancellation with the affected player as "you".
fn loss_body(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    recipients: &ir::PlayerSet,
    body: &ir::Program,
) -> Lowered<NodeBody> {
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
    lower(lowering, rest, EventAmount::Unavailable)
}

/// A resolution creates one finite replacement (rules 614.1a and 614.5).
/// Later instructions, including moving the resolving spell, remain in the
/// creator's program.
pub(super) fn next_loss(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::LoseGame,
        players,
    } = event
    else {
        return Ok(false);
    };
    if !matches!(limit, ir::ReplacementLimit::NextOccurrence)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || scope.created_replacement_frame.is_none()
        || scope.spell_mode
        || scope.extent == Extent::Branch
        || scope.emitter.depth() != 0
        || !scope.emitter.body_is_empty()
        || !scope.emitter.has_no_captures()
        || scope.bindings.announces()
        || scope.effect_body.is_some()
    {
        return Ok(false);
    }
    scope.effect_body = Some(Box::new(loss_body(lowering, event, players, body)?));
    let _controller = scope.controller();
    let ability = scope.ability();
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    crate::oracle_node::operation::apply(
        scope,
        ActionKind::ReplaceNextGameLoss,
        vec![ability, duration],
        1,
    );
    Ok(true)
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
    // Only a rule about objects has an object that received the damage.
    lowering.replaced_recipient = matches!(
        event,
        ir::ReplacementEvent::Damage(damage)
            if matches!(damage.recipients, ir::DamageRecipients::Objects(_))
    );
    let lowered = lower_with_reflexive(lowering, &rest.instructions, amount);
    lowering.replaced_recipient = false;
    let lowered = lowered?;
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

/// "If damage would be dealt to ..., ... instead": no damage is dealt, and
/// the text runs in its place for "that many" (rule 614.1a). "That player"
/// and "that creature" name the one that would have been dealt the damage.
pub(super) fn cancelled_damage(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    rest: &[ir::Instruction],
) -> Lowered<NodeAbility> {
    let recipients = if let ir::ReplacementEvent::Damage(damage) = event {
        Some(&damage.recipients)
    } else {
        None
    };
    lowering.replaced_recipient = matches!(recipients, Some(ir::DamageRecipients::Objects(_)));
    lowering.replaced_player = matches!(recipients, Some(ir::DamageRecipients::Players(_)));
    let lowered = lower_with_reflexive(lowering, rest, EventAmount::Counted);
    lowering.replaced_recipient = false;
    lowering.replaced_player = false;
    let lowered = lowered?;
    let rule = super::damage_rule::lower(lowering, event, DamageChange::CancelForBody, None)?;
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

/// "If damage is prevented this way, ...": the instructions after a
/// prevention that a resolution creates are the event body of its ability
/// (rule 615.5). `one_source` says that the effect names one source, which
/// "that source" then reads. Returns whether the body lowers; an ability has
/// one.
pub(super) fn after_created_prevention(
    lowering: &mut Lowering,
    scope: &mut Scope,
    prevented: u32,
    rest: &[ir::Instruction],
    one_source: bool,
) -> bool {
    if scope.effect_body.is_some() {
        return false;
    }
    lowering.replaced_source = one_source;
    lowering.rider_target = RiderTarget::Open;
    let amount = EventAmount::Prevented {
        result: prevented,
        read: None,
    };
    let lowered = lowering.trial(|lowering| lower_with_reflexive(lowering, rest, amount));
    lowering.replaced_source = false;
    let named = std::mem::take(&mut lowering.rider_target);
    let lowered = lowered.filter(|body| body.scheduled.is_none() || scope.scheduled.is_none());
    scope.effect_body = lowered.map(|mut body| {
        if let Some(watch) = body.scheduled.take() {
            scope.scheduled = Some(watch);
        }
        if let RiderTarget::Named(slot) = named {
            body.rider_target = Some(slot);
        }
        Box::new(body)
    });
    scope.effect_body.is_some()
}

/// "The next time you would draw a card this turn, ... instead.": the
/// resolution creates the replacement, and the rest of its text is the event
/// body of its ability. It ends with the later draws of the instruction that
/// it took the first draw of.
pub(super) fn next_draw(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::Draw,
        players,
    } = event
    else {
        return Ok(false);
    };
    // The controller's draw, or the draw of the one player that the text
    // names.
    let ir::PlayerSet::One(drawer) = players else {
        return Ok(false);
    };
    if !matches!(limit, ir::ReplacementLimit::NextOccurrence)
        || !matches!(duration, ir::Duration::EndOfTurn)
        // A spell has its own programs for a replaced draw.
        || scope.created_replacement_frame == Some(false)
        || !scope.final_step
        || scope.extent != Extent::Whole
        || !scope.emitter.body_is_empty()
        || !scope.emitter.has_no_captures()
        || scope.effect_body.is_some()
    {
        return Ok(false);
    }
    let protected = if matches!(drawer, ir::PlayerRef::AbilityController) {
        ProtectedPlayers::Controller
    } else {
        ProtectedPlayers::None
    };
    let Some((false, mut rest)) = replacing(protected, body) else {
        return Ok(false);
    };
    // Another drawer performs the body, as its "you". A body that also
    // names the controller of the ability has no lowering.
    if protected != ProtectedPlayers::Controller {
        let mut performer = AsPerformer::default();
        let mut steps = ir::Program { instructions: rest };
        steps.walk_mut(&mut performer);
        if performer.names_controller {
            return Ok(false);
        }
        rest = steps.instructions;
    }
    // The body can name the one target that the ability announced. The
    // effect keeps it.
    lowering.rider_target = RiderTarget::Open;
    let lowered = lowering.trial(|lowering| own_draw(lowering, rest));
    let named = std::mem::take(&mut lowering.rider_target);
    let Some(mut lowered) = lowered else {
        return Ok(false);
    };
    let target = match named {
        RiderTarget::Named(slot) => {
            let Some(target) = scope.bindings.sole_target(slot) else {
                return Ok(false);
            };
            lowered.rider_target = Some(slot);
            Some(target.register)
        }
        RiderTarget::Open | RiderTarget::Closed => None,
    };
    if target.is_none() && scope.bindings.announces() {
        return Ok(false);
    }
    scope.effect_body = Some(Box::new(lowered));
    let drawer = if protected == ProtectedPlayers::Controller && target.is_none() {
        None
    } else {
        Some(players::lower_player(lowering, scope, drawer)?)
    };
    let _player = scope.controller();
    let ability = scope.ability();
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::CreateReplacementEffect));
    let inputs = [Some(ability), Some(duration), drawer, target]
        .into_iter()
        .flatten()
        .gather();
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateReplacementEffect,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(true)
}

/// In the body that the drawing player performs, "they" is its "you".
#[derive(Default)]
struct AsPerformer {
    names_controller: bool,
}

impl VisitorMut for AsPerformer {
    fn player_ref_end(&mut self, player: &mut ir::PlayerRef) {
        if matches!(player, ir::PlayerRef::EventSubject) {
            *player = ir::PlayerRef::AbilityController;
        } else if matches!(player, ir::PlayerRef::AbilityController) {
            // Also each name that this visitor wrote: it visits each once.
            self.names_controller = true;
        }
    }
}

/// The body in place of the controller's own draw. It may not draw itself,
/// and it ends with the later draws of the instruction, as their number.
fn own_draw(lowering: &mut Lowering, mut rest: Vec<ir::Instruction>) -> Lowered<NodeBody> {
    let alone = lower(lowering, &rest, EventAmount::Unavailable)?;
    if draws(&alone) {
        let program = ir::Program { instructions: rest };
        return Err(lowering.refuse(
            "Program",
            &program,
            NodeCapability::Engine("no draw inside a body in place of its own draw"),
        ));
    }
    rest.push(later_draws());
    lower(lowering, &rest, EventAmount::Counted)
}

/// "If ... would draw a card, instead ...": the draw rule runs the rest of
/// the text as an event body. A body in place of the controller's own draw
/// ends with the later draws of the instruction, so it may not draw itself:
/// its rule would apply to that draw again (rule 614.5).
pub(super) fn in_place_of_draw(
    lowering: &mut Lowering,
    players: ProtectedPlayers,
    (except_first, first_each_turn): (bool, bool),
    body: &ir::Program,
    refusal: Refused,
) -> Lowered<NodeAbility> {
    let Some((optional, rest)) = replacing(players, body) else {
        return Err(refusal);
    };
    let lowered = match players {
        ProtectedPlayers::Controller
            if !optional && let Some(payment) = super::draw_payment::payment(&rest) =>
        {
            payment.lower(lowering)?
        }
        ProtectedPlayers::Controller | ProtectedPlayers::Each => {
            match lowering.trial(|lowering| own_draw(lowering, rest.clone())) {
                Some(lowered) => lowered,
                None => return Err(refusal),
            }
        }
        ProtectedPlayers::Opponents
        | ProtectedPlayers::None
        | ProtectedPlayers::Chosen
        | ProtectedPlayers::Enchanted => lower(lowering, &rest, EventAmount::Unavailable)?,
    };
    let rule = DrawRule {
        players,
        optional,
        except_first_in_draw_step: except_first,
        first_each_turn,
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

/// The instructions that happen in place of the draw, and whether the drawing
/// player may keep the draw instead.
fn replacing(
    players: ProtectedPlayers,
    body: &ir::Program,
) -> Option<(bool, Vec<ir::Instruction>)> {
    let flat = draw_rule::instructions(body);
    let owned = |others: &[&ir::Instruction]| {
        others
            .iter()
            .map(|instruction| (*instruction).clone())
            .gather::<Vec<_>>()
    };
    let (optional, cancels, others) = match flat.others.as_slice() {
        [
            ir::Instruction::Optional {
                decider,
                body: inner,
            },
        ] => {
            let inner = draw_rule::instructions(inner);
            let decider = ir::PlayerSet::One(decider.clone());
            if !draw_rule::is_drawing(&decider, players) {
                return None;
            }
            (true, flat.cancels + inner.cancels, owned(&inner.others))
        }
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::ChooseAction {
                        actor,
                        options,
                        villainous: false,
                    },
                ..
            },
        ] if draw_rule::is_drawing(actor, players) => {
            // "You may instead": each option cancels the draw, also beside
            // the cancel of the whole body.
            let (cancels, others) = draw_rule::replacing_option(players, options)
                .map(|(cancels, others)| (cancels, owned(&others)))
                .or_else(|| one_of_several(players, actor, options))?;
            (true, usize::from(flat.cancels + cancels > 0), others)
        }
        others => (false, flat.cancels, owned(others)),
    };
    // Only the drawing player's own rule may be declined here.
    (cancels == 1 && !others.is_empty() && (!optional || players == ProtectedPlayers::Controller))
        .then_some((optional, others))
}

/// "You may instead choose [this] or [that] and ...": the last option only
/// draws, and the others replace the draw, so the player who takes the
/// replacement chooses among them.
fn one_of_several(
    players: ProtectedPlayers,
    actor: &ir::PlayerSet,
    options: &[ir::Operand],
) -> Option<(usize, Vec<ir::Instruction>)> {
    let (keep, others) = options.split_last()?;
    let ir::Operand::Program(keep) = keep else {
        return None;
    };
    if others.len() < 2 || !draw_rule::merely_draws(players, keep) {
        return None;
    }
    let replacing = others
        .iter()
        .map(|option| {
            let ir::Operand::Program(option) = option else {
                return None;
            };
            let flat = draw_rule::instructions(option);
            (flat.cancels == 1).then(|| {
                let instructions = flat.others.iter().map(|one| (*one).clone()).gather();
                ir::Operand::Program(ir::Program { instructions })
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let choice = ir::Instruction::Effect {
        result: ir::ResultId(u32::MAX),
        operation: ir::Operation::ChooseAction {
            actor: actor.clone(),
            options: replacing,
            villainous: false,
        },
    };
    Some((1, vec![choice]))
}

/// Whether the body draws a card.
fn draws(body: &NodeBody) -> bool {
    vizier_content_magic::any_operation(&body.program.operations, &|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            } | vizier_rules::Operation::ProposeEventWithResult {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        )
    })
}

/// "Draw the later cards": the number of them is the amount of the record.
fn later_draws() -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(u32::MAX),
        operation: ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::EventAmount,
        },
    }
}

/// The body after the replaced event. A body that asks for a target, a
/// payment or a mode, or that leaves anything behind for the catalog, has no
/// owner.
pub(super) fn lower(
    lowering: &mut Lowering,
    instructions: &[ir::Instruction],
    amount: EventAmount,
) -> Lowered<NodeBody> {
    body(lowering, instructions, amount, false)
}

/// A body that can also create a reflexive trigger (rule 603.12). The
/// compiled rule then holds the trigger as its companion, or the ability that
/// created a prevention holds it as a linked ability.
pub(super) fn lower_with_reflexive(
    lowering: &mut Lowering,
    instructions: &[ir::Instruction],
    amount: EventAmount,
) -> Lowered<NodeBody> {
    body(lowering, instructions, amount, true)
}

fn body(
    lowering: &mut Lowering,
    instructions: &[ir::Instruction],
    amount: EventAmount,
    reflexive: bool,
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
        counts_damaged_players: lowered.counts_damaged_players,
        // "That player", whom the record of the body holds.
        event_player: lowered.event_player.filter(|_| lowering.replaced_player),
        scheduled: lowered
            .scheduled
            .clone()
            .filter(|part| reflexive && part.is_created_watch()),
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
