//! CR 702.113: announce an alternative cost and extra target as one casting form.
use crate::{AbilityAst, CardCoverage, CompiledAbility, CompiledCard};
use vizier_rules::{ActionKind, Capability, Operation, Register, Ruleset, ValueType};

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage.syntax_forms.insert("keyword.awaken".to_owned());
    coverage.mechanic_ids.insert("casting.awaken".to_owned());
}

pub(super) fn add_form(
    ability: &mut CompiledAbility,
    awaken: crate::AwakenSpec,
    ruleset: &Ruleset,
) -> Result<(), String> {
    let AbilityAst::SpellEffects(mut spell) = ability.ast.clone() else {
        return Err("awaken is a spell casting option".into());
    };
    if spell.mode_choice.is_some() {
        return Err("nested awaken casting forms are unsupported".into());
    }
    let normal = crate::ModeSpec {
        targets: spell.targets.clone(),
        effects: spell.effects.clone(),
        duration: spell.duration.clone(),
    };
    let mut awakened = normal.clone();
    awakened.targets.push(crate::ability_spec::one(
        crate::compiler_earthbend::land_target(),
    ));
    let mut program = ability.program.clone();
    let next =
        u16::try_from(ability.verification.register_count).map_err(|error| error.to_string())?;
    let target = Register::new(next, ValueType::Target);
    let amount = Register::new(
        next.checked_add(1).ok_or("awaken register bound")?,
        ValueType::Int,
    );
    program.parameters.push(target);
    if program.operations.pop() != Some(Operation::Return) {
        return Err("awaken body must end with Return".into());
    }
    program.operations.extend([
        Operation::ValidateTarget {
            target,
            target_spec: u32::try_from(awakened.targets.len())
                .map_err(|error| error.to_string())?,
        },
        Operation::ConstInt {
            out: amount,
            value: i64::from(awaken.amount),
        },
        Operation::ApplyAction {
            kind: ActionKind::Awaken,
            inputs: vec![target, amount],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program.required_capabilities.extend([
        Capability::TargetValidation,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::Awaken),
    ]);
    let verification = ruleset
        .verify(&program)
        .map_err(|error| error.to_string())?;
    ability.modes = vec![
        crate::CompiledMode {
            ordinal: 1,
            continuous_programs: ability.continuous_programs.clone(),
            targets: normal.targets.clone(),
            program: ability.program.clone(),
            verification: ability.verification,
        },
        crate::CompiledMode {
            ordinal: 2,
            continuous_programs: ability.continuous_programs.clone(),
            targets: awakened.targets.clone(),
            program,
            verification,
        },
    ];
    spell.mode_choice = Some(crate::ModeChoiceSpec {
        allow_repetition: false,
        extension: crate::ModeChoiceExtension {
            choose_on_resolution: false,
            awaken: Some(awaken),
            cleave: None,
            overload: None,
            escalate: None,
            entwine: None,
            spree_costs: Vec::new(),
            commander_both: false,
        },
        minimum: 1,
        maximum: 1,
        modes: vec![normal, awakened],
    });
    ability.ast = AbilityAst::SpellEffects(spell);
    ability.spec = crate::AbilitySpec::from_ast(&ability.ast);
    Ok(())
}

/// The casting option, rather than the ordinary spell instruction, requires
/// these capabilities. Keep ordinary mechanic descriptors stable.
pub(super) fn required_capabilities(card: &CompiledCard) -> impl Iterator<Item = Capability> + '_ {
    card.all_abilities()
        .filter(|ability| {
            ability
                .spec
                .mode_choice
                .as_ref()
                .is_some_and(|choice| choice.extension.awaken.is_some())
        })
        .flat_map(|ability| {
            ability
                .modes
                .iter()
                .flat_map(|mode| mode.program.required_capabilities.iter().copied())
        })
}

#[cfg(all(test, feature = "oracle-grammar"))]
#[path = "compiler_awaken_tests.rs"]
mod tests;
