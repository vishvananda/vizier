//! Resumption of optional choices that create linked exile permissions.
use super::{MagicCommandMeta, MagicEngine, MagicOutcome, ObjectChoiceContext};
use crate::game::in_flight::InFlightAction;
use vizier_core::ObjectId;

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: ObjectChoiceContext,
    source: Option<ObjectId>,
    object: Option<ObjectId>,
    continued: &mut InFlightAction,
) -> MagicOutcome {
    let source = source.expect("exile choice source");
    match context {
        ObjectChoiceContext::PlotLibrary => {
            crate::game::plot_library::finish(engine, meta, source, object)
        }
        ObjectChoiceContext::LinkedExileMana => {
            crate::game::linked_exile_mana::finish(engine, meta, source, object, continued)
        }
        _ => unreachable!("exile choice context"),
    }
}
