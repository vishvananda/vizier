use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    CounterPaymentSpec, EffectSpec, NumberExpr, NumberVariable, TargetChooser, TargetSpecPredicate,
    semantic_tag::objects::{
        EFFECT_COUNTER_TARGET_UNLESS_CONTROLLER_PAYS,
        EFFECT_COUNTER_TARGET_UNLESS_CONTROLLER_PAYS_ALTERNATIVES,
    },
};
use vizier_core::CanonicalHasher;

/// One-based ordinal of the target group a distribution divides its total
/// among. The lowered spells declare exactly one target group.
const DIVIDED_TARGET_GROUP: i64 = 1;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::CounterTargetUnlessControllerPays(spec) = effect else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let amount_register = Register::new(1, ValueType::Int);
    let tap_mana_lands = Register::new(2, ValueType::Bool);
    let empty_mana_pool = Register::new(3, ValueType::Bool);
    let mut parameters = vec![target];
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    if let Some((color, generic)) = spec.mana_alternative_values() {
        operations.push(Operation::ConstInt {
            out: amount_register,
            value: CounterPaymentSpec::encode_mana_alternatives(color, generic)?,
        });
    } else {
        match spec.mana_amount() {
            None => operations.push(Operation::ConstInt {
                out: amount_register,
                value: CounterPaymentSpec::TARGET_TOUGHNESS_SENTINEL,
            }),
            Some(NumberExpr::Constant(value)) => operations.push(Operation::ConstInt {
                out: amount_register,
                value: *value,
            }),
            Some(NumberExpr::Variable(NumberVariable::ChosenX)) => parameters.push(amount_register),
            Some(
                NumberExpr::Variable(
                    NumberVariable::Star
                    | NumberVariable::TargetManaValue
                    | NumberVariable::ControllerSpeed,
                )
                | NumberExpr::Add(_, _)
                | NumberExpr::Extension(
                    crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
                    | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
                    | crate::NumberQuery::ControlledPermanentColorCount
                    | crate::NumberQuery::SelectedManaSymbols { .. }
                    | crate::NumberQuery::ControlledBasicLandTypeCount
                    | crate::NumberQuery::GraveyardCardTypeCount(_)
                    | crate::NumberQuery::TimesKicked(_)
                    | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
                    | crate::NumberQuery::ControllerAttackingCreatureCount
                    | crate::NumberQuery::ControlledColoredCreaturesCount(_)
                    | crate::NumberQuery::ControllerHandCardCount
                    | crate::NumberQuery::ControllerCommanderColorCount
                    | crate::NumberQuery::ControlledCreatureCount
                    | crate::NumberQuery::AdditionalCostObjectPower
                    | crate::NumberQuery::GrantingObjectCounterCount(_)
                    | crate::NumberQuery::SourceCounterCount(_),
                )
                | NumberExpr::Subtract(_, _),
            ) => return None,
        }
    }
    operations.extend([
        Operation::ConstBool {
            out: tap_mana_lands,
            value: spec.tap_mana_lands_if_unpaid,
        },
        Operation::ConstBool {
            out: empty_mana_pool,
            value: spec.empty_mana_pool_if_unpaid,
        },
        Operation::ApplyAction {
            kind: ActionKind::CounterTargetUnlessControllerPays,
            inputs: vec![target, amount_register, tap_mana_lands, empty_mana_pool],
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CounterTargetUnlessControllerPays),
        ]),
        operations,
    })
}

pub(super) fn lower_distribute_counters(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::DistributeCounters {
            counter: counter_kind,
            amount,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Spell
        || target_spec.minimum != 0
        || target_spec.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || target_spec.predicate
            != TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
        || !target_spec.distinct
        || target_spec.chooser != TargetChooser::AbilityController
        || !matches!(amount, NumberExpr::Variable(NumberVariable::ChosenX))
    {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    let amount = Register::new(1, ValueType::Int);
    let target_group = Register::new(2, ValueType::Int);
    let targets = Register::new(3, ValueType::TargetSet);
    let counter = Register::new(4, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DistributeCounters),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: target_group,
                value: DIVIDED_TARGET_GROUP,
            },
            Operation::Select {
                out: targets,
                selector: vizier_rules::SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, target_group],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: counter,
                value: counter_kind.runtime_tag(),
            },
            Operation::ApplyAction {
                kind: ActionKind::DistributeCounters,
                inputs: vec![targets, counter, amount, target_group],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, spec: &CounterPaymentSpec) {
    hash.tag(EFFECT_COUNTER_TARGET_UNLESS_CONTROLLER_PAYS);
    if let Some((color, generic)) = spec.mana_alternative_values() {
        hash.tag(EFFECT_COUNTER_TARGET_UNLESS_CONTROLLER_PAYS_ALTERNATIVES);
        hash.tag(color.runtime_bit());
        hash.i64(generic);
    } else {
        match spec.mana_amount() {
            Some(amount) => crate::hash::hash_number_expr(hash, amount),
            None => hash.tag(crate::semantic_tag::objects::COUNTER_PAYMENT_TARGET_TOUGHNESS_AMOUNT),
        }
    }
    hash.bool(spec.tap_mana_lands_if_unpaid);
    hash.bool(spec.empty_mana_pool_if_unpaid);
}

#[cfg(test)]
mod tests {
    use crate::{
        NumberExpr, NumberVariable, TargetSpecComparison, TargetSpecNumericComparison,
        TargetSpecNumericValue, TargetSpecObjectRole, TargetSpecPredicate, compile_oracle_fixture,
        default_ruleset,
    };
    use vizier_rules::{ActionKind, Capability, Operation};

    #[test]
    fn chosen_x_counter_compiles_to_a_mana_value_target() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000701","name":"Any X Counter","layout":"normal","mana_cost":"{X}{U}","type_line":"Instant","oracle_text":"Counter target spell with mana value X."}"#;
        let compiled = compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
            .expect("chosen-X counter");
        assert!(matches!(
            &compiled.abilities[0].spec.targets[0].predicate,
            TargetSpecPredicate::ObjectNumericComparison(TargetSpecNumericComparison {
                role: TargetSpecObjectRole::Spell,
                required_types,
                value: TargetSpecNumericValue::ManaValue,
                comparison: TargetSpecComparison::Equal,
                operand: NumberExpr::Variable(NumberVariable::ChosenX),
            }) if required_types.is_empty()
        ));
        let program = &compiled.abilities[0].program;
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::CounterStackObject))
        );
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::ApplyAction {
                    kind: ActionKind::CounterStackObject,
                    continuation_slot: None,
                    ..
                },
                Operation::Return,
            ]
        ));
        distributed_counters_and_chosen_x_definition_are_independent();
    }

    const DISTRIBUTE_TEXT: &str =
        "Distribute X +1/+1 counters among any number of target creatures.";
    const X_DEFINITION_TEXT: &str = "X is the number of artifact and/or creature cards in an opponent's graveyard as you cast this spell.";

    fn distributing_spell(oracle_id: &str, oracle_text: &str) -> String {
        format!(
            r#"{{"oracle_id":"{oracle_id}","name":"Distributing Spell","layout":"normal","mana_cost":"{{X}}{{B}}","type_line":"Sorcery","oracle_text":"{oracle_text}","colors":["B"]}}"#
        )
    }

    fn rendered_text(source: &str) -> String {
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_oracle_fixture(source, &ruleset).expect("distributing spell");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_cardpack_artifact(source, &evidence)
            .expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("loaded pack");
        crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("rendered text")
    }

    /// The distribution effect and the clause that fixes X are independent
    /// owners: each compiles, renders, and round trips on its own.
    fn distributed_counters_and_chosen_x_definition_are_independent() {
        let ruleset = default_ruleset().expect("ruleset");
        let paired = distributing_spell(
            "00000000-0000-0000-0000-000000000702",
            &format!("{X_DEFINITION_TEXT}\\n{DISTRIBUTE_TEXT}"),
        );
        let compiled =
            compile_oracle_fixture(&paired, &ruleset).expect("distribution with X definition");
        assert_eq!(compiled.abilities.len(), 1);
        let ability = &compiled.abilities[0];
        assert_eq!(
            ability.spec.variable_definition,
            Some(crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards)
        );
        assert_eq!(ability.spec.targets.len(), 1);
        assert_eq!(ability.spec.targets[0].minimum, 0);
        assert_eq!(
            ability.spec.targets[0].maximum,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS
        );
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::DistributeCounters))
        );
        assert_eq!(
            rendered_text(&paired),
            format!("{X_DEFINITION_TEXT}\n{DISTRIBUTE_TEXT}")
        );

        // The same distribution without the X-defining clause keeps a chosen
        // X and renders only its own sentence.
        let alone = distributing_spell("00000000-0000-0000-0000-000000000703", DISTRIBUTE_TEXT);
        let compiled = compile_oracle_fixture(&alone, &ruleset).expect("distribution alone");
        assert_eq!(compiled.abilities[0].spec.variable_definition, None);
        assert_eq!(rendered_text(&alone), DISTRIBUTE_TEXT);
    }

    #[test]
    fn fixed_payment_counter_with_draw_compiles_as_one_resolution() {
        crate::compiler::spell_sequence::tests::spell_clauses_with_a_draw_suffix_compile_as_one_resolution();
    }
}
