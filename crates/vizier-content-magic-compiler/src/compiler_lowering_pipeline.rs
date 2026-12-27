//! Magic policy and bookkeeping around the shared compilation procedure.
use super::{
    CardCoverage, CompiledAbility, Diagnostic, LowerRequest, Ruleset, UnsupportedReason,
    cardpack_ruleset, linked, lower_resolution_programs, record_required_capabilities,
    resolution_payment_effect_program, verify_supporting_programs,
};
use linked::{
    LinkedOrigin, record_linked_ability, returns_damage_history_arrivals_watching_control,
};
use std::borrow::Cow;
use vizier_content_text::compilation::AbilityCompiler;
use vizier_rules::Program;
type Granted = (u32, crate::AbilityAst, &'static str, &'static str);
pub(super) struct Compiler<'a, 'b> {
    pub(super) ruleset: &'a Ruleset,
    pub(super) abilities: &'b mut Vec<CompiledAbility>,
    pub(super) coverage: &'b mut CardCoverage,
}
pub(super) struct Prepared {
    request: LowerRequest,
    spec: crate::AbilitySpec,
    granted: Vec<Granted>,
}
pub(super) struct Lowered<'a> {
    program: Program,
    scheduled: Option<crate::compiler_schedule::ScheduledLink>,
    continuous: Vec<Program>,
    ruleset: Cow<'a, Ruleset>,
}
pub(super) struct Verified<'a> {
    primary: CompiledAbility,
    mechanic: &'static str,
    scheduled: Option<crate::compiler_schedule::ScheduledLink>,
    random: Option<crate::compiler_random::RandomLink>,
    arms_control_loss_sacrifice: bool,
    granted: Vec<Granted>,
    ruleset: Cow<'a, Ruleset>,
}
impl<'a> AbilityCompiler for Compiler<'a, '_> {
    type Input = LowerRequest;
    type Prepared = Prepared;
    type Lowered = Lowered<'a>;
    type Verified = Verified<'a>;
    type Output = ();
    type Error = String;
    fn prepare(&self, mut request: LowerRequest) -> Prepared {
        // Each expanded activation needs its own issued command handle.
        while matches!(request.ast, crate::AbilityAst::ActivatedEffects { .. })
            && self.abilities.iter().any(|ability| {
                usize::try_from(ability.face_index) == Ok(request.face)
                    && usize::try_from(ability.ordinal) == Ok(request.ability)
            })
        {
            request.ability += 1;
        }
        // Composite static grants share a printed clause ordinal, but every
        // companion must retain its own identity on that face.
        let mut grant_index = request.ability;
        while self.abilities.iter().any(|ability| {
            usize::try_from(ability.face_index) == Ok(request.face)
                && ability.ordinal == u32::MAX - u32::try_from(grant_index).expect("grant ordinal")
        }) {
            grant_index += 1;
        }
        let mut granted = crate::compiler_granted_ability::prepare_granted_abilities(
            &mut request.ast,
            grant_index,
        );
        let ward_mechanic = if crate::compiler_cloak::requires_profile(&request.ast) {
            "cloak"
        } else {
            request.mechanic
        };
        granted.extend(crate::compiler_disguise::granted_ward(
            ward_mechanic,
            request.ability,
        ));
        if request.mechanic == "blitz" {
            granted.push(crate::compiler_blitz::death_ability(request.ability));
        }
        let spec = crate::AbilitySpec::from_ast(&request.ast);
        Prepared {
            request,
            spec,
            granted,
        }
    }
    fn lower(&self, prepared: &Prepared) -> Result<Lowered<'a>, String> {
        crate::compiler_subgame::verify_stage(&prepared.spec, self.ruleset)
            .map_err(|error| error.to_string())?;
        let (program, scheduled, continuous) = lower_resolution_programs(&prepared.spec)?;
        let ruleset =
            cardpack_ruleset(self.ruleset, &program).map_err(|error| error.to_string())?;
        Ok(Lowered {
            program,
            scheduled,
            continuous,
            ruleset,
        })
    }
    fn verify(&self, prepared: Prepared, lowered: Lowered<'a>) -> Result<Verified<'a>, String> {
        let Prepared {
            request,
            spec,
            granted,
        } = prepared;
        let LowerRequest {
            ast,
            syntax,
            mechanic,
            source,
            face,
            ability,
        } = request;
        let Lowered {
            program,
            scheduled: scheduled_link,
            continuous: continuous_programs,
            ruleset: verification,
        } = lowered;
        let ruleset: &Ruleset = &verification;
        let random_link = crate::compiler_random::random_link(&spec);
        let scheduled_group = super::link_group::unused(face, ability, self.abilities);
        let link = scheduled_link
            .as_ref()
            .map(|_| crate::AbilityLink {
                group: scheduled_group,
                role: crate::AbilityLinkRole::LinkedReference,
            })
            .or_else(|| {
                crate::compiler_hideaway::primary_link(&spec, ability, face, self.abilities)
            })
            .or_else(|| crate::compiler_imprint::primary_link(&spec, ability, face, self.abilities))
            .or_else(|| crate::compiler_copy::entry_link(syntax, ability))
            .or_else(|| {
                crate::compiler_granted_ability::regeneration_rider_ordinal(&spec).map(|_| {
                    crate::AbilityLink {
                        group: scheduled_group,
                        role: crate::AbilityLinkRole::LinkedReference,
                    }
                })
            })
            .or_else(|| {
                crate::compiler_ordered_zones::aura_reanimation::is_entry(&spec).then_some(
                    crate::AbilityLink {
                        group: scheduled_group,
                        role: crate::AbilityLinkRole::LinkedReference,
                    },
                )
            })
            .or_else(|| {
                returns_damage_history_arrivals_watching_control(&spec).then(|| {
                    crate::AbilityLink {
                        group: u32::try_from(ability).expect("source ability index fits u32"),
                        role: crate::AbilityLinkRole::LinkedReference,
                    }
                })
            });
        let arms_control_loss_sacrifice = returns_damage_history_arrivals_watching_control(&spec);
        let condition_program = crate::compiler_trigger_condition::program(&spec)
            .or_else(|| crate::compiler_ordered_zones::condition_program(&spec));
        let payment_preparation_program =
            resolution_payment_effect_program(&spec, |payment| &payment.preparation_effects);
        let payment_alternate_program =
            resolution_payment_effect_program(&spec, |payment| &payment.alternate_effects);
        let modes = crate::compiler_modal::lower_modes(&spec, ruleset);
        let (report, modes) = ruleset
            .verify(&program)
            .and_then(|verification| modes.map(|modes| (verification, modes)))
            .and_then(|(verification, modes)| {
                verify_supporting_programs(
                    ruleset,
                    condition_program
                        .iter()
                        .chain(payment_preparation_program.iter())
                        .chain(payment_alternate_program.iter())
                        .chain(continuous_programs.iter()),
                )?;
                Ok((verification, modes))
            })
            .map_err(|error| error.to_string())?;

        let mechanic_id = crate::compiler_activation_word::mechanic(&source, &spec, mechanic);
        let primary = CompiledAbility {
            face_index: u32::try_from(face).expect("source face index fits u32"),
            ordinal: u32::try_from(ability).expect("source ability index fits u32"),
            intrinsic: true,
            class_level: None,
            solved: false,
            level_range: None,
            source,
            syntax_origin: None,
            x_not_zero: false,
            chosen_cost_objects: None,
            context_syntax: Vec::new(),
            syntax_form: syntax.to_owned(),
            mechanic_id,
            link,
            ast,
            spec,
            program,
            condition_program,
            activation_cost_adjustment: None,
            activation_mana_colors_among: None,
            static_value: None,
            payment_preparation_program,
            payment_alternate_program,
            event_body: None,
            continuous_programs,
            verification: report,
            modes,
            display: None,
            tokens: Vec::new(),
            keywords: Vec::new(),
            trigger_captures: None,
            payment_capture: None,
            entry_subtype: None,
            trigger_optional: false,
            resolves_with_illegal_targets: false,
            uses_attached_object: false,
            resolution_number_choice: None,
            resolution_subgame: None,
            static_selector: None,
            static_condition: None,
            named_conjure: Vec::new(),
            rampage: false,
        };
        Ok(Verified {
            primary,
            mechanic,
            scheduled: scheduled_link,
            random: random_link,
            arms_control_loss_sacrifice,
            granted,
            ruleset: verification,
        })
    }
    fn record(&mut self, verified: Verified<'a>) {
        let Verified {
            primary,
            mechanic,
            scheduled: scheduled_link,
            random: random_link,
            arms_control_loss_sacrifice,
            granted: granted_abilities,
            ruleset: verification,
        } = verified;
        let ruleset: &Ruleset = &verification;
        let abilities = &mut *self.abilities;
        let coverage = &mut *self.coverage;
        let face = usize::try_from(primary.face_index).expect("source face fits usize");
        let ability = usize::try_from(primary.ordinal).expect("source ordinal fits usize");
        let ast = primary.ast.clone();
        let source = primary.source.clone();
        coverage.syntax_forms.insert(primary.syntax_form.clone());
        coverage.mechanic_ids.insert(primary.mechanic_id.clone());
        if primary.resolution_subgame.is_some()
            || crate::compiler_subgame::definition(&primary.spec).is_some()
        {
            coverage
                .required_capabilities
                .insert(vizier_rules::Capability::Subgames);
        }
        record_required_capabilities(
            coverage,
            &primary.program,
            primary.condition_program.as_ref(),
            primary.payment_preparation_program.as_ref(),
            primary.payment_alternate_program.as_ref(),
            &primary.continuous_programs,
            &primary.modes,
        );
        let scheduled_group = primary.link.map_or(ability, |link| {
            usize::try_from(link.group).expect("bounded link group")
        });
        let arms_aura_departure =
            crate::compiler_ordered_zones::aura_reanimation::is_entry(&primary.spec);
        let regeneration_rider =
            crate::compiler_granted_ability::regeneration_rider_ordinal(&primary.spec);
        abilities.push(primary);
        if arms_aura_departure {
            record_linked_ability(
                crate::compiler_ordered_zones::aura_reanimation::departure(
                    face,
                    ability,
                    scheduled_group,
                    source.clone(),
                    ruleset,
                ),
                LinkedOrigin { face, ability },
                abilities,
                coverage,
            );
        }
        if let Some(scheduled) = &scheduled_link {
            record_linked_ability(
                crate::compiler_schedule::linked_scheduled_action(
                    face,
                    scheduled_group,
                    &ast,
                    source.clone(),
                    mechanic,
                    scheduled,
                    ruleset,
                ),
                LinkedOrigin { face, ability },
                abilities,
                coverage,
            );
        }
        linked::record_control_loss_sacrifices(
            LinkedOrigin { face, ability },
            &source,
            arms_control_loss_sacrifice.then_some(crate::AbilityLinkRole::Pair),
            scheduled_link.as_ref(),
            ruleset,
            abilities,
            coverage,
        );
        if let Some(random) = random_link {
            record_linked_ability(
                crate::compiler_random::linked_random_outcome(
                    face,
                    ability,
                    &ast,
                    source.clone(),
                    mechanic,
                    &random,
                    ruleset,
                ),
                LinkedOrigin { face, ability },
                abilities,
                coverage,
            );
        }
        for (ordinal, granted_ast, granted_syntax, granted_mechanic) in granted_abilities {
            match crate::compiler_granted_ability::lower(
                face,
                ordinal,
                &granted_ast,
                source.clone(),
                granted_syntax,
                granted_mechanic,
                ruleset,
            ) {
                Ok(granted_abilities) => {
                    for mut granted in granted_abilities {
                        if regeneration_rider == Some(granted.ordinal) {
                            granted.link = Some(crate::AbilityLink {
                                group: u32::try_from(scheduled_group).expect("bounded link group"),
                                role: crate::AbilityLinkRole::Pair,
                            });
                        }
                        coverage.syntax_forms.insert(granted.syntax_form.clone());
                        coverage.mechanic_ids.insert(granted.mechanic_id.clone());
                        coverage
                            .required_capabilities
                            .extend(granted.program.required_capabilities.iter().copied());
                        if let Some(condition) = &granted.condition_program {
                            coverage
                                .required_capabilities
                                .extend(condition.required_capabilities.iter().copied());
                        }
                        for mode in &granted.modes {
                            coverage
                                .required_capabilities
                                .extend(mode.program.required_capabilities.iter().copied());
                        }
                        for contribution in &granted.continuous_programs {
                            coverage
                                .required_capabilities
                                .extend(contribution.required_capabilities.iter().copied());
                        }
                        abilities.push(granted);
                    }
                }
                Err(detail) => coverage.diagnostics.push(Diagnostic {
                    reason: UnsupportedReason::InvalidIr,
                    face: Some(face),
                    ability: Some(ability),
                    source_start: 0,
                    source_end: 0,
                    detail,
                }),
            }
        }
    }
}

#[cfg(test)]
#[path = "compiler_lowering_pipeline_tests.rs"]
mod tests;
