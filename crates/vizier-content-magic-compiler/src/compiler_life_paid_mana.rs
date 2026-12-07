use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    AbilityAst, EffectDuration, EffectSpec, LifePaidManaPermissionSpec, ManaKind,
    ability_spec::spell_effects,
};

pub(super) fn life_paid_colorless(life_cost: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::CreateLifePaidManaPermission(
                LifePaidManaPermissionSpec {
                    life_cost,
                    mana_kind: ManaKind::Colorless,
                    mana_amount: 1,
                    duration: EffectDuration::UntilEndOfTurn,
                },
            )],
            None,
        ),
        "spell.create_life_paid_mana_permission",
        "mana.permission.life_payment_until_end_of_turn",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::CreateLifePaidManaPermission(spec) = effect else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let life_cost = Register::new(1, ValueType::Int);
    let mana_kind = Register::new(2, ValueType::Int);
    let mana_amount = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateLifePaidManaPermission,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: life_cost,
                value: i64::from(spec.life_cost),
            },
            Operation::ConstInt {
                out: mana_kind,
                value: crate::mana_kind_program_tag(spec.mana_kind),
            },
            Operation::ConstInt {
                out: mana_amount,
                value: i64::from(spec.mana_amount),
            },
            Operation::ConstDuration {
                out: duration,
                value: crate::compiler_continuous_effect::duration_kind(spec.duration.clone()),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateLifePaidManaPermission,
                inputs: vec![player, life_cost, mana_kind, mana_amount, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fictional_source_compiles_to_life_paid_mana_permission() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"11111111-2222-4333-8444-555555555555","name":"Vital Exchange","layout":"normal","mana_cost":"{1}{G}","type_line":"Sorcery","oracle_text":"Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("fictional source");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if matches!(spell.effects.as_slice(), [
                    EffectSpec::CreateLifePaidManaPermission(LifePaidManaPermissionSpec {
                        life_cost: 1,
                        mana_kind: ManaKind::Colorless,
                        mana_amount: 1,
                        duration: EffectDuration::UntilEndOfTurn,
                    })
                ])
        ));
        assert_eq!(
            compiled.abilities[0].spec.effects,
            [EffectSpec::CreateLifePaidManaPermission(
                LifePaidManaPermissionSpec {
                    life_cost: 1,
                    mana_kind: ManaKind::Colorless,
                    mana_amount: 1,
                    duration: EffectDuration::UntilEndOfTurn,
                }
            )]
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateLifePaidManaPermission,
                            ..
                        }
                    )
                })
        );
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
    }
}
