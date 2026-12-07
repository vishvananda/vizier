impl MagicEngine {
    pub(super) fn resolve_top(&mut self, meta: MagicCommandMeta, object: ObjectId) -> MagicOutcome {
        let Some(role) = self
            .state
            .objects()
            .get(object)
            .map(|value| value.role.clone())
        else {
            return faulted(EngineFault::StackObject);
        };
        match role {
            ObjectRole::Spell(spell) => self.resolve_spell(meta, object, &spell),
            ObjectRole::StackAbility(ability) => self.resolve_stack_ability(meta, object, &ability),
            ObjectRole::InherentAbility(ability) => {
                super::speed::resolve(self, meta, object, &ability)
            }
            ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::Emblem { .. } => {
                faulted(EngineFault::InvalidStackRole)
            }
        }
    }

    pub(super) fn players_in_apnap_order(&self) -> Vec<PlayerId> {
        self.rules_query().players_in_apnap_order()
    }

    pub(super) fn participating_players(&self) -> Vec<PlayerId> {
        self.rules_query().participating_players()
    }
}

fn single_tap_state_choice_target(effects: &[ProgramEffect]) -> Option<ObjectId> {
    let [
        ProgramEffect::ChooseTappedState {
            target: TargetRef::Object(target),
        },
    ] = effects
    else {
        return None;
    };
    Some(*target)
}

include!("resolve_program_inputs.rs");

#[path = "resolve_lifecycle.rs"]
mod lifecycle;
pub(in crate::game) use lifecycle::resolving_mutations;
pub(super) use lifecycle::{start_resolving, stop_resolving};

include!("resolve_prevention_rider.rs");
