//! The shared pass procedure reads Magic's admitted window and participant ring.
use super::MagicEngine;
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::priority::{AfterPass, Rules, StateAccess, after_pass};

struct Window<'a> {
    engine: &'a MagicEngine,
    holder: PlayerId,
    passed: &'a [PlayerId],
}
impl StateAccess for Window<'_> {
    type Player = PlayerId;
    type StackObject = ObjectId;

    fn holder(&self) -> PlayerId {
        self.holder
    }
    fn passed(&self) -> &[PlayerId] {
        self.passed
    }
    fn participants(&self) -> usize {
        self.engine
            .rules_query()
            .participating_players_iter()
            .count()
    }
    fn stack_top(&self) -> Option<ObjectId> {
        self.engine.stack_objects().last().copied()
    }
}
impl Rules for Window<'_> {
    fn next_player(&self, current: PlayerId) -> PlayerId {
        self.engine.next_player(current)
    }
}
pub(super) fn plan(
    engine: &MagicEngine,
    holder: PlayerId,
    passed: &[PlayerId],
    actor: PlayerId,
) -> Option<AfterPass<PlayerId, ObjectId>> {
    after_pass(
        &Window {
            engine,
            holder,
            passed,
        },
        actor,
    )
}
