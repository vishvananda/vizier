//! The mana that a triggered mana ability adds (rules 605.1b and 605.4a).

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, Register, ValueType};

use super::super::bindings::{EventPlayer, Extent, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::super::{players, values, vocabulary};
use super::{add, resolution};
use crate::ManaColor;

/// A mana trigger resolves at once for the player who tapped the permanent. A
/// leading object reads the observing source, an integer after the player
/// reads the type of mana produced, and a color after the player is that
/// player's answer.
pub(super) fn bonus(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    production: &ir::ManaProduction,
) -> Lowered<()> {
    if scope.extent != Extent::Whole
        || scope.bindings.announces()
        || scope.optional_resolution
        || !scope.emitter.body_is_empty()
    {
        return Err(refusal(lowering, production, "this mana trigger body"));
    }
    let chosen = matches!(
        production,
        ir::ManaProduction::Amount {
            color: ir::ManaColor::Chosen,
            amount: ir::Expr::Constant(1)
        }
    );
    let source = if chosen {
        if !lowering.single_entry_value().is_some_and(|kind| {
            kind == crate::EntryValueKind::Color || kind.excluded_color_index().is_some()
        }) {
            return Err(refusal(
                lowering,
                production,
                "mana of a color that nothing records in a mana trigger",
            ));
        }
        let Some(source) = scope.source_object() else {
            return Err(refusal(lowering, production, "this mana trigger body"));
        };
        Some(source)
    } else {
        None
    };
    let EventPlayer::ManaActivator { own, chosen_color } = scope.event_player else {
        return Err(refusal(
            lowering,
            production,
            "mana without an observed player",
        ));
    };
    let you = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let recipient_matches = if own {
        you
    } else {
        matches!(players, ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject))
    };
    if chosen_color && !recipient_matches {
        return Err(refusal(
            lowering,
            production,
            "recipient of the observed mana",
        ));
    }
    let player = lowering.field("players", |lowering| {
        if own && you {
            players::lower_player(lowering, scope, &ir::PlayerRef::EventSubject)
        } else {
            players::lower_single_player(lowering, scope, players)
        }
    })?;
    if scope.event_player != EventPlayer::Read(player) {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("mana trigger for another player than the one who tapped"),
        ));
    }
    if let Some(source) = source {
        let kind = scope.emitter.register(ValueType::Int);
        scope.emitter.require(vizier_rules::Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: kind,
            kind: vizier_rules::QueryKind::ObjectChosenColor,
            inputs: vec![source],
        });
        let count = scope.emitter.constant(1);
        add(scope, player, kind, count);
    } else if matches!(production, ir::ManaProduction::SameTypeAsProduced) {
        let kind = scope.emitter.parameter(ValueType::Int);
        let count = scope.emitter.constant(1);
        add(scope, player, kind, count);
    } else if let Some(choice) = resolution::choice(production) {
        any_color(lowering, scope, player, production, &choice)?;
    } else {
        fixed_kind(lowering, scope, player, production)?;
    }
    scope.event_player = EventPlayer::ManaRecipient(player);
    scope.mana_productions = 1;
    Ok(())
}

fn refusal(lowering: &mut Lowering, production: &ir::ManaProduction, gap: &'static str) -> Refused {
    lowering.refuse("ManaProduction", production, NodeCapability::Engine(gap))
}

/// Mana of one of the five colors. The answer to the trigger names one kind,
/// so every mana of the trigger has it.
fn any_color(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    choice: &resolution::Choice<'_>,
) -> Lowered<()> {
    if choice.colors.len() != ManaColor::ALL.len() {
        return Err(refusal(
            lowering,
            production,
            "a choice among some colors in a mana trigger",
        ));
    }
    if choice.each && !matches!(choice.amount, ir::Expr::Constant(1)) {
        return Err(refusal(
            lowering,
            production,
            "several color choices in one mana trigger",
        ));
    }
    let color = scope.emitter.parameter(ValueType::Color);
    let count = scope
        .emitter
        .constant(if let ir::Expr::Constant(amount @ 1..) = choice.amount {
            *amount
        } else {
            return Err(refusal(
                lowering,
                production,
                "a computed amount of a chosen color in a mana trigger",
            ));
        });
    super::super::operation::apply(
        scope,
        vizier_rules::ActionKind::ProduceColoredMana,
        vec![player, color, count],
        1,
    );
    Ok(())
}

/// One fixed kind, a printed or a counted number of times.
fn fixed_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
) -> Lowered<()> {
    if let ir::ManaProduction::Amount { color, amount } = production {
        let kind = vocabulary::mana_kind(lowering, color)?;
        let kind = scope
            .emitter
            .constant(crate::compiler_mana::mana_kind_tag(kind));
        let count = lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, amount)
        })?;
        // The trigger binds the player and no other input.
        if scope.emitter.parameters().len() > 1 {
            return Err(refusal(
                lowering,
                production,
                "a mana trigger count that reads another input",
            ));
        }
        add(scope, player, kind, count);
        return Ok(());
    }
    if let Some((color, times)) = resolution::uniform(production) {
        let kind = vocabulary::mana_kind(lowering, color)?;
        let kind = scope
            .emitter
            .constant(crate::compiler_mana::mana_kind_tag(kind));
        let count = scope.emitter.constant(times);
        add(scope, player, kind, count);
        return Ok(());
    }
    Err(refusal(
        lowering,
        production,
        "this production in a mana trigger",
    ))
}
