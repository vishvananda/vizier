//! Resolve a keyword-owned optional casting answer without duplicating its rule.
use super::{MagicCommandMeta, MagicEngine, MagicOutcome, ObjectChoiceContext, ObjectId};
impl MagicEngine {
    pub(super) fn finish_keyword_choice(
        &mut self,
        meta: MagicCommandMeta,
        source: Option<ObjectId>,
        selected: Option<ObjectId>,
        context: ObjectChoiceContext,
    ) -> MagicOutcome {
        super::super::linked_keyword_cast::finish(
            self,
            meta,
            source.expect("keyword source"),
            selected,
            context == ObjectChoiceContext::MiracleCast,
        )
    }
}
