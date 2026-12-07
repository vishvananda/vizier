//! CR 702.96 and 702.148: lower the printed and text-changed casting forms through the
//! same Oracle compiler. No resolution-time text or card identity dispatch.
use crate::{AbilityAst, CardCoverage, CompiledAbility};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextChange {
    Cleave,
    Overload,
}

impl TextChange {
    pub(super) fn keyword(self) -> &'static str {
        match self {
            Self::Cleave => "Cleave",
            Self::Overload => "Overload",
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::Cleave => "cleave",
            Self::Overload => "overload",
        }
    }
}

pub(super) fn record(coverage: &mut CardCoverage, kind: TextChange) {
    coverage
        .syntax_forms
        .insert(format!("keyword.{}", kind.id()));
    coverage
        .mechanic_ids
        .insert(format!("casting.{}", kind.id()));
}

pub(super) fn add_form(
    ability: &mut CompiledAbility,
    altered: &CompiledAbility,
    cost: crate::ManaCostExpr,
    kind: TextChange,
    ruleset: &vizier_rules::Ruleset,
    mode_bound_search: bool,
) -> Result<(), &'static str> {
    let (AbilityAst::SpellEffects(mut spell), AbilityAst::SpellEffects(other)) =
        (ability.ast.clone(), &altered.ast)
    else {
        return Err("text-changing cast requires two spell instructions");
    };
    if spell.mode_choice.is_some()
        || other.mode_choice.is_some()
        || (kind == TextChange::Overload && !other.targets.is_empty())
    {
        return Err("unsupported nested casting forms");
    }
    let modes = [&spell, other]
        .into_iter()
        .map(|spell| crate::ModeSpec {
            targets: spell.targets.clone(),
            effects: spell.effects.clone(),
            duration: spell.duration.clone(),
        })
        .collect();
    spell.mode_choice = Some(crate::ModeChoiceSpec {
        allow_repetition: false,
        extension: crate::ModeChoiceExtension {
            choose_on_resolution: false,
            commander_both: false,
            spree_costs: Vec::new(),
            cleave: (kind == TextChange::Cleave).then(|| crate::CleaveCostSpec {
                mana_cost: cost.clone(),
                mechanic: altered.mechanic_id.clone(),
            }),
            awaken: None,
            overload: (kind == TextChange::Overload).then_some(cost),
            escalate: None,
            entwine: None,
        },
        minimum: 1,
        maximum: 1,
        modes,
    });
    let mut compiled_modes =
        vizier_content_text::mode::lower_modes(&[&*ability, altered], |form| {
            Ok::<_, std::convert::Infallible>(vizier_content_text::mode::LoweredMode {
                targets: form.spec.targets.clone(),
                program: form.program.clone(),
                verification: form.verification,
            })
        })
        .expect("two admitted casting forms");
    for (mode, form) in compiled_modes.iter_mut().zip([&*ability, altered]) {
        mode.continuous_programs
            .clone_from(&form.continuous_programs);
    }
    ability.ast = AbilityAst::SpellEffects(spell);
    ability.spec = crate::AbilitySpec::from_ast(&ability.ast);
    if mode_bound_search {
        // Both branches use the existing selected-library search instruction,
        // which owns its choice at resolution and survives recipient replay.
        compiled_modes = crate::compiler_modal::lower_modes(&ability.spec, ruleset)
            .map_err(|_| "invalid selected-library mode")?;
        ability.program = crate::compiler_selected_library::lower(&ability.spec)
            .ok_or("missing selected-library outer program")?;
        let program_ruleset = crate::compiler::cardpack_ruleset(ruleset, &ability.program)
            .map_err(|_| "invalid selected-library outer ruleset")?;
        ability.verification = program_ruleset
            .verify(&ability.program)
            .map_err(|_| "invalid selected-library outer program")?;
    }
    ability.modes = compiled_modes;
    Ok(())
}

#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_overload_tests.rs"]
mod tests;

#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_cleave_tests.rs"]
mod cleave_tests;
