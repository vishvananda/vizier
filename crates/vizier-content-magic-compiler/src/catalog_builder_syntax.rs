//! Capture exact link assignments before the assembler finishes its graph.
use super::{CatalogBuilder, PrimaryProgramIds};
use crate::{
    AbilityDefinition, AbilitySource, CatalogError, CompiledAbility, LinkedAbility, ProgramId,
};
use vizier_content_text::syntax_binding::SyntaxBinding;
use vizier_rules::Program;

impl CatalogBuilder {
    pub(super) fn record_ability(
        &mut self,
        source: &CompiledAbility,
        definition: AbilityDefinition,
        primary: PrimaryProgramIds,
        modes: &[ProgramId],
        continuous: &[ProgramId],
    ) -> Result<(), CatalogError> {
        if let Some(records) = &mut self.syntax {
            let origins = source
                .syntax_origin
                .map(|syntax| (syntax, None))
                .into_iter()
                .chain(
                    source
                        .context_syntax
                        .iter()
                        .map(|origin| (origin.identity(), Some(origin.value()))),
                );
            let count = usize::from(source.syntax_origin.is_some()) + source.context_syntax.len();
            let mut linked = None;
            for (index, (syntax, context)) in origins.enumerate() {
                if definition.primary_program() != Some(primary.resolution)
                    || context.is_some_and(|context| {
                        !source.intrinsic
                            || context.face_index != source.face_index
                            || !context.subject.matches_spec(&source.spec)
                            || !context.subject.matches_definition(&definition)
                    })
                {
                    return Err(CatalogError::InvalidReference);
                }
                if linked.is_none() {
                    linked = Some(LinkedAbility {
                        definition: definition.clone(),
                        programs: {
                            let mut bindings =
                                program_bindings(source, primary, modes, continuous)?;
                            if let Some(adjustment) = definition
                                .activation
                                .as_ref()
                                .and_then(|activation| activation.cost_adjustment)
                            {
                                let compiled = source
                                    .activation_cost_adjustment
                                    .as_ref()
                                    .ok_or(CatalogError::InvalidReference)?;
                                bindings.push((adjustment.program, compiled.program.clone()));
                            }
                            for contribution in &definition.static_contributions {
                                if let Some(value) = contribution.value {
                                    let compiled = source
                                        .static_value
                                        .as_ref()
                                        .ok_or(CatalogError::InvalidReference)?;
                                    bindings.push((value.program, compiled.program.clone()));
                                }
                            }
                            bindings.extend(super::target_values::bindings(source, &definition));
                            if let Some(choice) = &definition.mode_choice {
                                for (mode, compiled) in choice.modes.iter().zip(&source.modes) {
                                    bindings.extend(
                                        mode.continuous_programs
                                            .iter()
                                            .copied()
                                            .zip(compiled.continuous_programs.iter().cloned()),
                                    );
                                }
                            }
                            bindings
                        },
                        costs: costs::bindings(source, &definition)?,
                    });
                }
                records.push(SyntaxBinding {
                    subject: AbilitySource {
                        ability: definition.id,
                        face_index: source.face_index,
                        ordinal: source.ordinal,
                        source: source.source.clone(),
                        syntax_form: source.syntax_form.clone(),
                        mechanic_id: source.mechanic_id.clone(),
                        context: context.cloned(),
                    },
                    syntax,
                    definition: if index + 1 == count {
                        linked.take().expect("linked origin prepared")
                    } else {
                        linked.as_ref().expect("linked origin prepared").clone()
                    },
                });
            }
        }
        self.catalog.push_ability(definition);
        Ok(())
    }
}
fn program_bindings(
    source: &CompiledAbility,
    primary: PrimaryProgramIds,
    modes: &[ProgramId],
    continuous: &[ProgramId],
) -> Result<Vec<(ProgramId, Program)>, CatalogError> {
    if modes.len() != source.modes.len() || continuous.len() != source.continuous_programs.len() {
        return Err(CatalogError::InvalidReference);
    }
    let mut bindings = vec![(primary.resolution, source.program.clone())];
    for (id, program) in [
        (primary.condition, source.condition_program.as_ref()),
        (
            primary.payment_preparation,
            source.payment_preparation_program.as_ref(),
        ),
        (
            primary.payment_alternate,
            source.payment_alternate_program.as_ref(),
        ),
    ] {
        match (id, program) {
            (Some(id), Some(program)) => bindings.push((id, program.clone())),
            (None, None) => {}
            (Some(_), None) | (None, Some(_)) => return Err(CatalogError::InvalidReference),
        }
    }
    bindings.extend(
        modes
            .iter()
            .copied()
            .zip(source.modes.iter().map(|mode| mode.program.clone())),
    );
    bindings.extend(
        continuous
            .iter()
            .copied()
            .zip(source.continuous_programs.iter().cloned()),
    );
    Ok(bindings)
}
#[path = "catalog_builder_syntax_costs.rs"]
mod costs;
