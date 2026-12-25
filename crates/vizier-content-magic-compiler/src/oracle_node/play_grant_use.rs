//! "When you play a card this way, ...": an effect that happens each time the
//! player uses a permission that a resolution granted. It is a delayed
//! triggered ability (rule 603.7) that the grant makes for each card that it
//! names, so only a play by that grant fires it.
//!
//! The syntax tree does not say "cast a spell" apart from "play a card". An
//! effect that reads the played card is about the spell of that text, so the
//! fresh scope here binds no result and such an effect is refused.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ProgramKind, Register};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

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
