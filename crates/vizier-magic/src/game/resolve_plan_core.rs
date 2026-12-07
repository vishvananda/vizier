impl super::SpellResolutionPlan {
    /// The collections core actions may fill during spell resolution.
    pub(super) fn core_sink(&mut self) -> super::super::core_action_plan::CoreActionSink<'_> {
        super::super::core_action_plan::CoreActionSink {
            mutations: &mut self.mutations,
            requests: &mut self.requests,
            random_discards: &mut self.random_discards,
            conditional_zone_moves: &mut self.conditional_zone_moves,
            library_edits: &mut self.library_edits,
            effect_ids: &mut self.effect_ids,
            turn_after: &mut self.turn_after,
            before_requests: Some(&mut self.before_requests),
            after: Some(&mut self.after),
        }
    }
}
