#[allow(
    clippy::wildcard_imports,
    reason = "the staged resolver shares the resolution module's private planning vocabulary"
)]
use super::*;

impl MagicEngine {
    pub(in crate::game) fn resolve_staged_program_spell(
        &mut self,
        meta: MagicCommandMeta,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effects: Vec<ProgramEffect>,
        prelude: StagedSpellPrelude,
    ) -> MagicOutcome {
        let mut plan = match self.plan_spell_effects(spell_object, spell, effects) {
            Ok(plan) => plan,
            Err(error) => return faulted(error),
        };
        if let Some(outcome) =
            self.resolve_damage_after_spell_effects(meta, spell_object, &mut plan)
        {
            return outcome;
        }
        let plan = match self.staged_spell_boundary(spell_object, plan, prelude, true) {
            Ok(plan) => plan,
            Err(error) => return faulted(error),
        };
        self.commit_with_state_based_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(spell_object)),
            plan,
            self.priority_starter(),
        )
    }

    pub(in crate::game) fn plan_spell_effects(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effects: Vec<ProgramEffect>,
    ) -> Result<SpellResolutionPlan, EngineFault> {
        let continuous_count =
            super::super::effect_creation::created_effect_count(self.rules_query(), &effects)?;
        let effect_ids = self
            .state
            .effects()
            .next_ids_with_limit(continuous_count, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::EffectIdentity)?;
        let turn = self.active_flow().turn.clone();
        let mut plan = SpellResolutionPlan {
            reveal_grants: Vec::new(),
            mutations: Vec::new(),
            after: Vec::new(),
            before_requests: Vec::new(),
            middle_mutations: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            requests: Vec::new(),
            recipients: Vec::new(),
            source_assignments: Vec::new(),
            fight_after_modifier: None,
            from_each_after_modifier: Vec::new(),
            effect_ids: effect_ids.into_iter(),
            arrivals: Vec::new(),
            turn_before: turn.clone(),
            turn_after: turn,
        };
        for effect in effects {
            self.plan_program_effect(spell_object, spell, effect, &mut plan)?;
        }
        if plan.turn_before != plan.turn_after {
            plan.mutations.push(MagicEventKind::TurnChanged {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                before: plan.turn_before.clone(),
                after: plan.turn_after.clone(),
            });
        }
        Ok(plan)
    }

    pub(in crate::game) fn staged_spell_boundary(
        &self,
        spell_object: ObjectId,
        mut plan: SpellResolutionPlan,
        mut prelude: StagedSpellPrelude,
        finalize: bool,
    ) -> Result<BoundaryPlan, EngineFault> {
        let reference = self
            .rules_query()
            .resolution_reference(spell_object)
            .ok_or(EngineFault::StackObject)?;
        let mut before = (self.active_flow().stack.resolving.as_ref() != Some(&reference))
            .then(|| start_resolving(self, spell_object))
            .into_iter()
            .collect::<Vec<_>>();
        before.append(&mut prelude.mutations);
        let mut middle = prelude.mana_change.into_iter().collect::<Vec<_>>();
        middle.append(&mut plan.mutations);
        let mut zone_change_batches = Vec::new();
        if !plan.requests.is_empty() {
            zone_change_batches.push(plan.requests);
        }
        if finalize && matches!(reference, ObjectReference::Live(_)) {
            let owner = self.owner(spell_object).ok_or(EngineFault::SpellOwner)?;
            zone_change_batches.push(vec![super::super::adventure_layout::resolved_spell_move(
                self.rules_query(),
                spell_object,
                owner,
            )?]);
        }
        let mut after = plan.after;
        if finalize {
            after.push(stop_resolving(self, spell_object));
        }
        Ok(BoundaryPlan {
            lifelink: None,
            reveal_grants: plan.reveal_grants,
            payment_prefix: Vec::new(),
            before,
            before_zone_change_batches: prelude.zone_change_batches,
            middle,
            middle_zone_change_batches: plan.before_requests,
            post_middle: plan.middle_mutations,
            conditional_zone_moves: plan.conditional_zone_moves,
            library_edits: plan.library_edits,
            ordered_draws: Vec::new(),
            draws: plan.draws,
            random_discards: plan.random_discards,
            zone_change_batches,
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: prelude.mana_activations,
        })
    }
}
