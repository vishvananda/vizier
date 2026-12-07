impl MagicEngine {
    fn plan_queried_prevention(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        self.rules_query()
            .plan_prevention_effect(spell_object, spell, effect, plan)
    }

    fn plan_life_paid_mana_permission_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let ProgramEffect::CreateLifePaidManaPermission {
            player,
            life_cost,
            mana_kind,
            mana_amount,
            duration,
        } = effect
        else {
            unreachable!("life-paid mana helper called with another effect")
        };
        self.plan_life_paid_mana_permission(
            spell_object,
            spell,
            super::life_paid_mana::LifePaidManaPermissionRequest {
                player,
                life_cost,
                mana_kind,
                mana_amount,
                duration,
            },
            plan,
        )
    }

    fn plan_dying_creature_exile_replacement(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        target: &TargetRef,
        duration: vizier_rules::DurationKind,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        super::damage_death_replacement::plan_replacement(
            self,
            spell_object,
            spell,
            target,
            duration,
            plan,
        )
    }

    fn plan_prevention_counter_rider_effect(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        effect: ProgramEffect,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        let ProgramEffect::PreventionShieldWithCounterRider {
            target,
            amount,
            counter_kind,
            ability,
        } = effect
        else {
            unreachable!("counter-rider helper called with another effect")
        };
        self.plan_prevention_shield_with_counter_rider(
            spell_object,
            spell,
            &target,
            amount,
            super::prevention::CounterRiderRequest {
                counter_kind,
                definition: ability,
            },
            plan,
        )
    }

    fn plan_prevention_shield_with_counter_rider(
        &self,
        spell_object: ObjectId,
        spell: &crate::state::SpellState,
        target: &TargetRef,
        amount: i64,
        rider: super::prevention::CounterRiderRequest,
        plan: &mut SpellResolutionPlan,
    ) -> Result<(), EngineFault> {
        if amount == 0 {
            return Ok(());
        }
        if amount < 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        let rider_effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        let request = super::prevention::ShieldEventRequest {
            source: RulesSource::Object(ObjectReference::Live(spell_object)),
            controller: spell.controller,
            program: spell.program,
            target,
            amount,
            counter_rider: Some(rider),
        };
        let rider_event = super::prevention::counter_rider_event(self, rider_effect_id, &request)?;
        plan.mutations
            .push(super::prevention::shield_event_from_source_with_rider(
                self, effect_id, &request,
            )?);
        plan.mutations.push(rider_event);
        Ok(())
    }

    pub(super) fn counter_request(
        &self,
        target: &TargetRef,
    ) -> Result<Option<ZoneChangeRequest>, EngineFault> {
        super::zone_move::counter_request(self.rules_query(), target)
    }
}
