//! Heist a player's library, a digital keyword action: three nonland cards of
//! that library are drawn at random, the player who heists exiles one of them
//! face down, and may cast it for as long as it stays exiled, with mana of
//! any type. The other cards stay where they are, so the program moves and
//! names no other card.
//!
//! The draw is a chance selection, the pick a choice among the drawn library
//! cards, and the permission a granted one. Work: one scan of the library.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, GrantMana, Operation, PlayActions,
    PlayFrequency, PlayPermission, PlayPermissionCards, PlayTerms, PlayWindow, PlayZone,
    RegionKind, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::operation::apply;
use super::{chance, movement, players};

/// The binding of the draw, which no printed selection uses.
const DRAWN: u32 = u32::MAX - 2;

/// The number of cards that a heist looks at.
const SEEN: i64 = 3;

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    // Only the controller of this effect gets the choice and the permission.
    if !players::is_controller(actor) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("heist by another player"),
        ));
    }
    let drawn = draw(lowering, scope, player)?;
    let owner = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let chosen = choose(scope, drawn, owner);
    let Some(exiled) = exile_face_down(scope, chosen) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("arrivals of a heisted card"),
        ));
    };
    permit(scope, exiled);
    Ok(())
}

/// The nonland cards of the library that chance draws.
fn draw(lowering: &mut Lowering, scope: &mut Scope, player: &ir::PlayerRef) -> Lowered<Register> {
    let step = ir::SelectionStep {
        binding: ir::SelectionId(DRAWN),
        chooser: ir::SelectionChooser::Chance,
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(player.clone()),
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::CardType(CardType::Land))),
        },
        count: ir::Count::AsManyAsCan(ir::Expr::Constant(SEEN)),
        constraints: Vec::new(),
    };
    chance::drawn_step(lowering, scope, &step)
}

/// The controller takes one of the drawn cards. The choice shows them the
/// drawn cards and no other card of the library.
fn choose(scope: &mut Scope, drawn: Register, owner: Register) -> Register {
    let controller = scope.controller();
    let one = scope.emitter.register(ValueType::Int);
    scope
        .emitter
        .push(Operation::ConstInt { out: one, value: 1 });
    let yes = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: yes,
        value: true,
    });
    let no = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: no,
        value: false,
    });
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    apply(
        scope,
        ActionKind::BindLibrarySelection,
        vec![controller, drawn, one, yes, no, owner],
        1,
    );
    let chosen = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: chosen,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    chosen
}

/// Exile the card face down; only the controller may look at it (rules
/// 406.3 and 406.3a). The result is the new object in exile.
fn exile_face_down(scope: &mut Scope, chosen: Register) -> Option<Register> {
    let region = movement::resolve_region(scope, RegionKind::Exile, None);
    let controller = scope.controller();
    let (operations, arrivals) = scope
        .emitter
        .move_arrivals(chosen, region, controller, None)?;
    for mut operation in operations {
        if let Operation::ProposeEventWithResult { inputs, .. } = &mut operation {
            // The last operand names the player who may look.
            inputs.push(controller);
        }
        scope.emitter.push(operation);
    }
    Some(arrivals)
}

/// "You may cast it for as long as it remains exiled, and mana of any type
/// can be spent to cast it" (rule 609.4b).
fn permit(scope: &mut Scope, exiled: Register) {
    let controller = scope.controller();
    let expiry = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: expiry,
        value: DurationKind::Permanent,
    });
    scope.emitter.push(Operation::EmitPlayPermission {
        permission: PlayPermission {
            zone: PlayZone::Exile,
            cards: PlayPermissionCards::Granted,
            actions: PlayActions::Spells,
            frequency: PlayFrequency::Unlimited,
            window: PlayWindow::AnyTurn,
            terms: PlayTerms {
                mana: GrantMana::AnyType,
                ..PlayTerms::default()
            },
        },
        predicate: None,
        inputs: vec![exiled, controller, expiry],
    });
}
