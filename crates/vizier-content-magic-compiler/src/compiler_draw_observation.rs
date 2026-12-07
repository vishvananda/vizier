use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{AbilityAst, ActivationSpec, EffectRecipient, EffectSpec, PermanentType};

pub(crate) fn draw_reveal_discard_unless(
    activation: ActivationSpec,
    allowed_type: PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::DrawRevealDiscardUnlessCardTypes {
                allowed_types: vec![allowed_type],
                recipient: EffectRecipient::AbilityController,
            }],
            duration: None,
        },
        "activated.draw_reveal_discard_unless_types",
        "card_flow.draw_reveal_discard_unless_types",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::DrawRevealDiscardUnlessCardTypes {
        allowed_types,
        recipient: EffectRecipient::AbilityController,
    } = effect
    else {
        return None;
    };
    let type_mask = allowed_types.iter().fold(0_i64, |mask, card_type| {
        mask | i64::from(card_type.runtime_bit())
    });
    let player = Register::new(0, ValueType::Player);
    let types = Register::new(1, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DrawRevealDiscardUnlessCardTypes),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: types,
                value: type_mask,
            },
            Operation::ApplyAction {
                kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
                inputs: vec![player, types],
                continuation_slot: Some(0),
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
    fn compiles_draw_reveal_conditional_discard_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000301","name":"Any Sailor","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Human","oracle_text":"{T}: Draw a card and reveal it. If it isn't a land card, discard it.","power":"1","toughness":"1"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("draw observation card");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one ability")
        };
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::DrawRevealDiscardUnlessCardTypes { allowed_types, .. }]
                if allowed_types == &[crate::PermanentType::Land]
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
                ..
            }
        )));
        let ruleset = crate::default_ruleset().expect("ruleset");
        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("canonical rules text");
        assert_eq!(
            rendered,
            "{T}: Draw a card and reveal it. If it isn't a land card, discard it."
        );
    }
}
