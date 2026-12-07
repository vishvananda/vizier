//! Route a linked keyword's optional cast to the canonical rules owner.
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_core::ObjectId;
pub(super) fn current_candidates(engine: &MagicEngine, object: ObjectId) -> Option<Vec<ObjectId>> {
    super::madness::current_candidates(engine, object)
        .or_else(|| super::miracle::current_candidates(engine, object))
}
pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    source: ObjectId,
    selected: Option<ObjectId>,
    miracle: bool,
) -> MagicOutcome {
    if miracle {
        super::miracle::finish(engine, meta, source, selected)
    } else {
        super::madness::finish(engine, meta, source, selected)
    }
}
