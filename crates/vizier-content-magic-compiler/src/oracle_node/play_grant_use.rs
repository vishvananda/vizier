//! "When you play a card this way, ...": an effect that happens each time the
//! player uses a permission that a resolution granted. It is a delayed
//! triggered ability (rule 603.7) that the grant makes for each card that it
//! names, so only a play by that grant fires it.
//!
//! The permission states the event and the effect. The engine counts each
//! use of the grant, so an event that names only casts is read for a
//! permission that only casts. An effect that reads the played card finds no
//! result in the fresh scope here and is refused.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ProgramKind, Register};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

/// Take the two effects "when you use this permission" and "do this" out of
/// the terms. `None` leaves the effects as they are: another event than a
/// use of this permission, or none.
pub(super) fn stated(
    effects: &mut Vec<ir::Operand>,
    action: &ir::CardPlayAction,
) -> Option<ir::Program> {
    let [ir::Operand::Event(event), ir::Operand::Program(body)] = effects.as_slice() else {
        return None;
    };
    if !any_use(event, action) {
        return None;
    }
    let body = body.clone();
    effects.clear();
    Some(body)
}

/// Whether the event happens at each use of the grant by its holder.
fn any_use(event: &ir::EventSpec, action: &ir::CardPlayAction) -> bool {
    let own = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    match action {
        ir::CardPlayAction::CastSpell => matches!(event, ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players,
            spells: ir::ObjectFilter::Any,
        } if own(players)),
        ir::CardPlayAction::PlayLand | ir::CardPlayAction::Either => matches!(event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::PlaysCard,
                players,
                objects: None,
            } if own(players)),
    }
}

/// The delayed ability for this body, as the register that the grant reads.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rule: &ir::PlayerRule,
    body: &ir::Program,
) -> Lowered<Register> {
    if scope.scheduled.is_some() || scope.extent == Extent::Branch {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("effect of a permission that is granted here"),
        ));
    }
    let mut later = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    later.emitter.begin_body();
    lowering.field("effects", |lowering| {
        super::body::lower_program(lowering, &mut later, body)
    })?;
    let program = later.emitter.finish(ProgramKind::TriggerResolution);
    let spec = super::trigger::spec(
        crate::TriggerEventKind::PlayerAction(
            vizier_content_magic::PlayerAction::UsePlayPermission,
        ),
        crate::TriggerSubject::Any,
    );
    scope.scheduled = Some(Box::new(super::group::part(
        super::group::triggered(spec, vec![crate::AbilityZone::Battlefield], program),
        super::group::PartRole::Scheduled,
    )));
    Ok(scope.ability())
}
