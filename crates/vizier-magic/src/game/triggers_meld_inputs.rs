//! A meld partner is selected at resolution and can be retained across entry.
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, StackChoices};

pub(super) fn objects(
    query: RulesQuery<'_>,
    program: &vizier_rules::Program,
    announced: &StackChoices,
    resolution: &StackChoices,
) -> Option<Vec<ObjectReference>> {
    let meld = crate::game::program_action::contains(
        &program.operations,
        vizier_rules::ActionKind::MeldObjects,
    );
    // Once retained, the same partner is present in both views of the choices.
    // Additional-cost selections do not supply a printed meld partner.
    announced
        .ordered_objects
        .iter()
        .filter(|_| !meld)
        .chain(resolution.ordered_objects.iter())
        .map(|reference| query.reference_object(reference).map(|_| reference.clone()))
        .collect()
}

pub(in crate::game) mod object_choice {
    //! Resume a printed resolution selection through its owning evaluator.
    use crate::game::triggers::{
        EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, OptionalDestructionChoice,
        ResolutionContext, StackChoices, faulted,
    };
    use vizier_core::ObjectId;
    impl MagicEngine {
        pub(in crate::game) fn resolve_stack_ability_object_choice_outcome(
            &mut self,
            meta: MagicCommandMeta,
            object: ObjectId,
            choices: StackChoices,
        ) -> MagicOutcome {
            let Some(ability) = self
                .rules_query()
                .resolution_ability(object)
                .map(std::borrow::Cow::into_owned)
            else {
                return faulted(EngineFault::StackObject);
            };
            let Some(definition) = self.pack.catalog().ability(ability.definition).cloned() else {
                return faulted(EngineFault::AbilityDefinition);
            };
            let searched = crate::game::resolution_object_choice::searched(self, &ability);
            if let Some(outcome) = crate::game::resolution_evaluation::begin_after_object_choice(
                self,
                meta,
                object,
                &choices,
                searched.clone(),
            ) {
                return outcome;
            }
            self.resolve_stack_ability_effects(
                meta,
                object,
                &ability,
                &definition,
                ResolutionContext {
                    applies: true,
                    program: None,
                    finalize: true,
                    choices,
                    optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                    source_plan: crate::game::payment::ManaSourcePaymentPlan::default(),
                    payment_change: searched.into_iter().collect(),
                    progress_change: None,
                    zone_change_requests: Vec::new(),
                    payment_zone_changes: Vec::new(),
                },
            )
        }
    }
}
