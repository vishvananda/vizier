use vizier_rules::Ruleset;

use crate::{AbilityAst, CompiledAbility, EffectSpec, StaticPermanentSelector};

#[path = "compiler_granted_ability_attached.rs"]
pub(crate) mod attached;

pub(crate) fn all_graveyard_creature_abilities() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::ActivatedAbilitiesFromCards(
            crate::activated_ability_cards::Source::AllGraveyardCreatures,
        )),
        "static.copy_activated_abilities_from_all_graveyards",
        "continuous.copy_activated_abilities_from_all_graveyards",
    )
}

#[cfg(test)]
#[path = "compiler_granted_ability_attached_subtype.rs"]
pub(crate) mod attached_subtype;

fn prepare_granted_ability(
    ast: &mut AbilityAst,
    ability: usize,
) -> Option<(u32, AbilityAst, &'static str, &'static str)> {
    let ordinal = u32::MAX
        .checked_sub(u32::try_from(ability).expect("source ability index fits u32"))
        .expect("granted ability ordinal");
    match ast {
        AbilityAst::StaticGrantAbility {
            granted,
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal,
            ..
        } => {
            *granted_ability_ordinal = ordinal;
            Some((
                ordinal,
                granted.as_ref().clone(),
                *granted_syntax,
                *granted_mechanic,
            ))
        }
        AbilityAst::SpellEffects(spell) => {
            let amount = spell.effects.iter().find_map(|effect| match effect {
                crate::EffectSpec::RampageGrant { amount, .. } => Some(*amount),
                _ => None,
            })?;
            for effect in &mut spell.effects {
                if let crate::EffectSpec::RampageGrant {
                    granted_ability_ordinal,
                    ..
                } = effect
                {
                    *granted_ability_ordinal = ordinal;
                }
            }
            Some((
                ordinal,
                crate::compiler_triggers::rampage_ability(amount),
                "trigger.rampage",
                "trigger.rampage",
            ))
        }
        _ => None,
    }
}

pub(super) fn prepare_granted_abilities(
    ast: &mut AbilityAst,
    ability: usize,
) -> Vec<(u32, AbilityAst, &'static str, &'static str)> {
    let mut granted = prepare_granted_ability(ast, ability)
        .into_iter()
        .collect::<Vec<_>>();
    if let Some(companion) = crate::compiler_aura_reincarnation::prepare(ast, ability) {
        granted.push(companion);
    }
    if let Some(companion) = crate::compiler_licid::prepare(ast, ability) {
        granted.push(companion);
    }
    if let Some(companion) = crate::compiler_role_reflexive::prepare(ast, ability) {
        granted.push(companion);
    }
    if let Some(companion) = crate::compiler_reflexive::prepare(ast, ability) {
        granted.push(companion);
    }
    if let AbilityAst::ActivatedEffects { effects, .. } = ast
        && let [
            EffectSpec::Regenerate {
                rider: Some(rider), ..
            },
        ] = effects.as_mut_slice()
    {
        rider.ordinal = u32::MAX - u32::try_from(ability).expect("regeneration companion ordinal");
        granted.push((
            rider.ordinal,
            *rider.ability.clone(),
            rider.syntax,
            rider.mechanic,
        ));
    }
    if let Some(companion) = crate::compiler_triggers::entry_energy_payment::prepare(ast, ability) {
        granted.push(companion);
    }
    let (effects, modes) = match ast {
        AbilityAst::ActivatedEffects {
            effects,
            mode_choice,
            ..
        }
        | AbilityAst::TriggeredEffects {
            effects,
            mode_choice,
            ..
        } => (effects, mode_choice.as_mut()),
        AbilityAst::SpellEffects(spell) => (&mut spell.effects, spell.mode_choice.as_mut()),
        AbilityAst::StaticEffects { effects, .. } => (effects, None),
        AbilityAst::StaticGrantAbility { .. } => return granted,
    };
    let ordinal = u32::MAX
        .checked_sub(u32::try_from(ability).expect("source ability index fits u32"))
        .expect("granted ability ordinal");
    if effects.contains(&EffectSpec::CipherEncode) {
        granted.push((
            (u32::MAX / 2)
                .checked_sub(u32::try_from(ability).expect("ability ordinal"))
                .expect("cipher ordinal"),
            crate::compiler_cipher::granted_trigger(),
            "internal.cipher_cast_copy",
            "internal.cipher_cast_copy",
        ));
    }
    if let Some(companion) = crate::compiler_earthbend::prepare(effects, modes, ordinal) {
        granted.push(companion);
    }
    for effect in effects {
        if let EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)) = effect {
            if let Some(ability) = &mut movement.granted {
                ability.ordinal = ordinal;
                granted.push((
                    ordinal,
                    ability.ability.clone(),
                    ability.syntax,
                    ability.mechanic,
                ));
            }
            continue;
        }
        let EffectSpec::GiveAbility {
            granted: nested,
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal,
            ..
        } = effect
        else {
            continue;
        };
        *granted_ability_ordinal = ordinal;
        granted.push((
            ordinal,
            nested.as_ref().clone(),
            *granted_syntax,
            *granted_mechanic,
        ));
    }
    granted
}

pub(super) fn regeneration_rider_ordinal(spec: &crate::AbilitySpec) -> Option<u32> {
    let [
        EffectSpec::Regenerate {
            rider: Some(rider), ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(rider.ordinal)
}

#[path = "compiler_static_attached_forest.rs"]
pub(crate) mod forest;
#[path = "compiler_static_attached_transformation.rs"]
mod transformation;

#[cfg(feature = "oracle-grammar")]
pub(super) use transformation::attached_with_ability;
pub(super) use transformation::lower_composed;

pub(crate) fn object_set_grant(
    selector: StaticPermanentSelector,
    (granted, granted_syntax, granted_mechanic): (AbilityAst, &'static str, &'static str),
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::StaticGrantAbility {
            condition: None,
            selector,
            granted: Box::new(granted),
            granted_syntax,
            granted_mechanic,
            granted_ability_ordinal: 0,
        },
        "static.object_set_grant_ability",
        "continuous.grant_ability",
    )
}

pub(super) fn lower(
    face: usize,
    ordinal: u32,
    ast: &AbilityAst,
    source: String,
    syntax: &str,
    mechanic: &str,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, String> {
    let spec = crate::AbilitySpec::from_ast(ast);
    let (program, scheduled, continuous_programs) =
        crate::compiler::lower_resolution_programs(&spec)?;
    let condition_program = crate::compiler_trigger_condition::program(&spec)
        .or_else(|| crate::compiler_ordered_zones::condition_program(&spec));
    let payment_preparation_program =
        crate::compiler::resolution_payment_effect_program(&spec, |payment| {
            &payment.preparation_effects
        });
    let payment_alternate_program =
        crate::compiler::resolution_payment_effect_program(&spec, |payment| {
            &payment.alternate_effects
        });
    let modes =
        crate::compiler_modal::lower_modes(&spec, ruleset).map_err(|error| error.to_string())?;
    let extended =
        crate::compiler::cardpack_ruleset(ruleset, &program).map_err(|error| error.to_string())?;
    let ruleset = extended.as_ref();
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    condition_program
        .iter()
        .try_for_each(|program| ruleset.verify(program).map(|_| ()))
        .map_err(|error| error.to_string())?;
    payment_preparation_program
        .iter()
        .chain(payment_alternate_program.iter())
        .try_for_each(|program| ruleset.verify(program).map(|_| ()))
        .map_err(|error| error.to_string())?;
    continuous_programs
        .iter()
        .try_for_each(|program| ruleset.verify(program).map(|_| ()))
        .map_err(|error| error.to_string())?;
    let mut abilities = Vec::new();
    if let Some(scheduled) = &scheduled {
        abilities.push(crate::compiler_schedule::linked_scheduled_action(
            face,
            usize::try_from(ordinal).expect("ordinal"),
            ast,
            source.clone(),
            mechanic,
            scheduled,
            ruleset,
        )?);
    }
    abilities.push(CompiledAbility {
        face_index: u32::try_from(face).expect("source face index fits u32"),
        ordinal,
        intrinsic: false,
        class_level: None,
        solved: false,
        level_range: None,
        source,
        syntax_origin: None,
        context_syntax: Vec::new(),
        syntax_form: syntax.to_owned(),
        mechanic_id: mechanic.to_owned(),
        link: scheduled.map(|_| crate::AbilityLink {
            group: ordinal,
            role: crate::AbilityLinkRole::LinkedReference,
        }),
        ast: ast.clone(),
        spec,
        program,
        condition_program,
        payment_preparation_program,
        payment_alternate_program,
        continuous_programs,
        verification,
        modes,
    });
    Ok(abilities)
}

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    transformation::assert_packet_contracts();
}
