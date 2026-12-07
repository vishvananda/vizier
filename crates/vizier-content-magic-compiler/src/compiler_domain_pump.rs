//! Domain's resolving modifier uses the ordinary pump and keyword owner. The
//! count is queried once at resolution and captured, rather than a live CDA.
use crate::{AbilityAst, AbilitySpec, EffectSpec, NumberExpr, NumberQuery, NumberVariable};
use vizier_rules::{Capability, Operation, Program, QueryKind, Register, ValueType};

pub(crate) fn spell(
    target: crate::TargetSpecPredicate,
    keyword: crate::GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(target)],
            vec![
                EffectSpec::Pump {
                    power: NumberExpr::Extension(NumberQuery::ControlledBasicLandTypeCount),
                    toughness: NumberExpr::Extension(NumberQuery::ControlledBasicLandTypeCount),
                    recipient: crate::EffectRecipient::Target,
                },
                EffectSpec::GrantKeyword {
                    keyword,
                    recipient: crate::EffectRecipient::Target,
                },
            ],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "spell.pump_and_keyword_eot",
        "continuous.target_power_toughness_and_keyword_until_end_of_turn",
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Pump {
            power, toughness, ..
        },
        EffectSpec::GrantKeyword { .. },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (*power == NumberExpr::Extension(NumberQuery::ControlledBasicLandTypeCount)
        && power == toughness)
        .then_some(())?;
    let mut ordinary = spec.clone();
    let EffectSpec::Pump {
        power, toughness, ..
    } = &mut ordinary.effects[0]
    else {
        return None;
    };
    *power = NumberExpr::Variable(NumberVariable::ChosenX);
    *toughness = power.clone();
    let mut program =
        crate::compiler_continuous_effect::combined_pump_keyword_resolution(&ordinary)?;
    let count = Register::new(2, ValueType::Int);
    let player = Register::new(
        program
            .operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::ConstInt { out, .. } | Operation::ConstDuration { out, .. } => {
                    Some(out.index)
                }
                _ => None,
            })
            .max()?
            .checked_add(1)?,
        ValueType::Player,
    );
    program.parameters.retain(|parameter| *parameter != count);
    program.parameters.push(player);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations.insert(
        1,
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledBasicLandTypeCount,
            inputs: vec![player],
        },
    );
    if spec.kind == crate::AbilityKind::Triggered {
        program.kind = vizier_rules::ProgramKind::TriggerResolution;
    }
    Some(program)
}
