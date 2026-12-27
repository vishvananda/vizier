//! Commit the entry plan with its prior object selections through one reducer.
use super::EntryExileResolution;
use crate::game::command::InitialMutation;
use crate::game::command::faulted;
use crate::game::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::game::{counted_replacement, life_replacement};
use crate::state::{AttackingEntry, MagicEventKind};
use vizier_core::ObjectId;
impl EntryExileResolution {
    /// As `commit`, after the controller has chosen the order of the rules for
    /// the counters that the permanent enters with (rule 616.1).
    pub(super) fn commit_ordered(
        self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        ids: (ObjectId, ObjectId),
        (changes, mutations): (Vec<InitialMutation>, Vec<MagicEventKind>),
        attacking: Option<AttackingEntry>,
    ) -> MagicOutcome {
        let (count_order, order) = match counted_replacement::plan_entry(engine, &mutations) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        if let Some(order) = order {
            return life_replacement::suspend(engine, meta, order.proposal, order.options);
        }
        // The answers are in `count_order`; the question has no later use.
        let answered = life_replacement::clear_completed_cursor(engine);
        engine.count_order = count_order;
        let outcome = self.commit(engine, meta, ids, (changes, mutations), attacking);
        engine.count_order.clear();
        if outcome.refused() {
            engine.in_flight = answered;
        }
        outcome
    }

    fn commit(
        self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        (object, successor): (ObjectId, ObjectId),
        (changes, mutations): (Vec<InitialMutation>, Vec<MagicEventKind>),
        attacking: Option<AttackingEntry>,
    ) -> MagicOutcome {
        crate::game::resolution_evaluation::devour::sacrifices::commit(
            engine,
            meta,
            crate::game::resolution_evaluation::devour::sacrifices::Entry {
                object,
                successor,
                mutations,
                attacking,
                changes,
                reveals: self.revealed,
            },
        )
    }
}
