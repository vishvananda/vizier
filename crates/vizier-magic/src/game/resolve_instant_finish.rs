//! Commit a resolved instant and its final spell zone change.
use super::{
    BoundaryPlan, EngineFault, InstantResolutionEffects, MagicCommandMeta, MagicEngine,
    MagicEventKind, MagicOutcome, ObjectId, ObjectReference, RulesSource, faulted, stop_resolving,
};

impl MagicEngine {
    pub(in crate::game) fn finish_instant(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        effects: InstantResolutionEffects,
    ) -> MagicOutcome {
        self.finish_instant_with_middle(meta, spell_object, effects, Vec::new())
    }

    pub(in crate::game) fn finish_instant_with_middle(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        effects: InstantResolutionEffects,
        middle: Vec<MagicEventKind>,
    ) -> MagicOutcome {
        self.finish_instant_with_reveals(meta, spell_object, effects, middle, Vec::new())
    }

    pub(in crate::game) fn finish_instant_with_reveals(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        effects: InstantResolutionEffects,
        middle: Vec<MagicEventKind>,
        reveal_grants: Vec<Vec<MagicEventKind>>,
    ) -> MagicOutcome {
        let mut plan = match self.instant_finish_plan(spell_object, effects, middle) {
            Ok(plan) => plan,
            Err(error) => return faulted(error),
        };
        plan.reveal_grants = reveal_grants;
        self.commit_with_state_based_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(spell_object)),
            plan,
            self.priority_starter(),
        )
    }

    pub(in crate::game) fn instant_finish_plan(
        &self,
        spell_object: ObjectId,
        effects: InstantResolutionEffects,
        middle: Vec<MagicEventKind>,
    ) -> Result<BoundaryPlan, EngineFault> {
        let owner = self.owner(spell_object).ok_or(EngineFault::SpellOwner)?;
        let spell_request = crate::game::adventure_layout::resolved_spell_move(
            self.rules_query(),
            spell_object,
            owner,
        )?;
        let zone_change_batches = vec![effects.requests, vec![spell_request]];
        let mut after = effects.after;
        after.push(stop_resolving(self, spell_object));
        Ok(BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: effects.mutations,
            before_zone_change_batches: effects.before_zone_change_batches,
            middle,
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: effects.conditional_zone_moves,
            library_edits: effects.library_edits,
            ordered_draws: Vec::new(),
            draws: effects.draws,
            random_discards: effects.random_discards,
            zone_change_batches,
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        })
    }
}
