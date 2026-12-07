//! X chosen creatures connive in order, then their controller may phase out a subset.

use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityKind, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    TargetSpecPredicate,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, QueryKind, Register, SelectorKind,
    ValueType,
};

pub(crate) fn connive_then_phase_out() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::chosen_x(
                TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature]),
            )],
            vec![
                EffectSpec::Connive {
                    recipient: EffectRecipient::Target,
                    count: NumberExpr::Constant(1),
                },
                EffectSpec::SubsetPhaseOut,
            ],
            None,
        ),
        "spell.x_controlled_creatures_connive_may_phase_out",
        "connive.x_controlled_creatures",
    )
}

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || target_spec.minimum != 0
        || target_spec.maximum != MAXIMUM_BOUNDED_ITEMS
        || !target_spec.distinct
        || target_spec.chooser != crate::TargetChooser::AbilityController
        || target_spec.predicate
            != TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature])
        || !matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::Connive {
                    recipient: EffectRecipient::Target,
                    count: NumberExpr::Constant(1)
                },
                EffectSpec::SubsetPhaseOut
            ]
        )
    {
        return None;
    }

    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let target = Register::new(2, ValueType::Target);
    let target_controller = Register::new(3, ValueType::Player);
    let one = Register::new(4, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::Connive),
            Capability::CoreAction(ActionKind::SubsetPhaseOut),
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: target_controller,
                        kind: QueryKind::TargetController,
                        inputs: vec![target],
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::Connive,
                        inputs: vec![target, target_controller, one],
                        continuation_slot: Some(0),
                        item_bound: MAXIMUM_BOUNDED_ITEMS,
                    },
                ],
            },
            Operation::ApplyAction {
                kind: ActionKind::SubsetPhaseOut,
                inputs: vec![targets],
                continuation_slot: Some(1),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) fn assert_connive_plan_contract() {
    let source = r#"{"oracle_id":"af714f2e-96cf-49d2-bbfb-d6750c1da554","name":"Generic Connive Plan","layout":"normal","mana_cost":"{X}{1}{U}","type_line":"Instant","oracle_text":"Each of X target creatures you control connive. You may have any number of them phase out."}"#;
    let ruleset = crate::default_ruleset().unwrap();
    let compiled = crate::compile_json_line(source, &ruleset).unwrap();
    let program = &compiled.abilities[0].program;
    assert!(matches!(program.operations[2], Operation::ForEach { .. }));
    assert!(matches!(
        program.operations[3],
        Operation::ApplyAction {
            kind: ActionKind::SubsetPhaseOut,
            ..
        }
    ));
    let exemplar = r#"{"oracle_id":"b2f43df5-ec64-4375-b67f-b198732ab0b1","name":"Change of Plans","layout":"normal","mana_cost":"{X}{1}{U}","type_line":"Instant","keywords":["Connive"],"oracle_text":"Each of X target creatures you control connive. You may have any number of them phase out. (To have a creature connive, draw a card, then discard a card. If you discarded a nonland card, put a +1/+1 counter on that creature. Treat phased-out permanents and anything attached to them as though they don't exist until their controller's next turn.)"}"#;
    let card = crate::compile_json_line(exemplar, &ruleset).expect("printed connive plan");
    assert!(lower_spec(&card.abilities[0].spec).is_some());
    let selected =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("ruleset");
    let catalog = crate::build_catalog(vec![card], &selected).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("rendered connive plan");
    assert_eq!(
        rendered,
        "Each of X target creatures you control connive. You may have any number of them phase out."
    );
}
