//! Room unlocking uses ordinary payment, but never creates an ability on the stack.
use super::{
    BoundaryPlan, CommandRejection, MagicEngine, MagicEventKind, MagicOutcome, ObjectReference,
    RegularActivationCommit, RulesSource, rejected,
};
impl MagicEngine {
    #[cold]
    #[inline(never)]
    pub(super) fn finish_room_unlock_as_special_action(
        &mut self,
        commit: RegularActivationCommit,
    ) -> MagicOutcome {
        let RegularActivationCommit {
            activation: _,
            meta,
            source,
            definition,
            before_mana,
            after_mana,
            mut source_plan,
            random_discards,
            suspended,
            ..
        } = commit;
        let Some(selection) = super::super::room::unlock_selection(self.pack.catalog(), definition)
        else {
            self.in_flight = suspended;
            return rejected(CommandRejection::UnknownAbility);
        };
        let events = super::super::room::mutations(
            self.rules_query(),
            &crate::state::TargetRef::Object(source),
            selection,
            Some(true),
            meta.player,
        );
        if events.is_empty() {
            self.in_flight = suspended;
            return rejected(CommandRejection::UnknownAbility);
        }
        super::super::mana_damage::retain_cursor(
            self,
            &source_plan.mana_activations,
            suspended.as_ref(),
        );
        source_plan.mutations.push(MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: after_mana,
        });
        source_plan.mutations.extend(events);
        let outcome = self.commit_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(source)),
            BoundaryPlan {
                before: source_plan.mutations,
                random_discards,
                zone_change_batches: source_plan.zone_change_batches,
                mana_activations: source_plan.mana_activations,
                ..BoundaryPlan::default()
            },
        );
        self.restore_activation_suspension(outcome.refused(), suspended);
        outcome
    }
}
