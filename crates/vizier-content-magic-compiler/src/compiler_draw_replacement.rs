use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, Operation, Program, ProgramKind, ValueType,
};
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, Register};

use crate::{
    DRAW_REPLACEMENT_COUNT_CAPTURE, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    ReplacementEffectSpec,
};

pub(crate) fn outside_game_draw(
    activation: crate::ActivationSpec,
) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::OutsideGameCardDraw {
                    recipient: EffectRecipient::AbilityController,
                },
            )],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "activated.create_outside_game_draw_replacement",
        "replacement.outside_game_card_draw",
    )
}

pub(crate) fn library_selection_draw(
    activation: crate::ActivationSpec,
) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::LibrarySelectionDraw {
                    count: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::AbilityController,
                },
            )],
            Some(crate::EffectDuration::UntilEndOfTurn),
        ),
        "activated.create_library_selection_draw_replacement",
        "replacement.library_selection_draw",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if matches!(
        effect,
        EffectSpec::ReplacementEffect(ReplacementEffectSpec::OutsideGameCardDraw {
            recipient: EffectRecipient::AbilityController,
        })
    ) {
        return Some(outside_game_card_draw_replacement());
    }
    let EffectSpec::ReplacementEffect(ReplacementEffectSpec::LibrarySelectionDraw {
        count: NumberExpr::Variable(NumberVariable::ChosenX),
        recipient: EffectRecipient::AbilityController,
    }) = effect
    else {
        return None;
    };
    Some(library_selection_draw_replacement())
}

fn outside_game_card_draw_replacement() -> Program {
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateReplacementEffect,
        )]),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn library_selection_draw_replacement() -> Program {
    let player = Register::new(0, ValueType::Player);
    let ability = Register::new(1, ValueType::Ability);
    let count = Register::new(2, ValueType::Int);
    let duration = Register::new(3, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, ability, count],
        captures: vec![CaptureSpec {
            tag: DRAW_REPLACEMENT_COUNT_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateReplacementEffect,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: DRAW_REPLACEMENT_COUNT_CAPTURE,
                value: count,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use crate::{AbilityAst, EffectSpec, NumberExpr, NumberVariable, ReplacementEffectSpec};

    #[test]
    fn next_draw_library_selection_compiles_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Generic Selection Lamp","layout":"normal","mana_cost":"{10}","type_line":"Artifact","oracle_text":"{X}, {T}: The next time you would draw a card this turn, instead look at the top X cards of your library, put all but one of them on the bottom of your library in a random order, then draw a card. X can't be 0."}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("library-selection replacement");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one ability");
        };
        assert!(matches!(ability.ast, AbilityAst::ActivatedEffects { .. }));
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::LibrarySelectionDraw {
                    count: NumberExpr::Variable(NumberVariable::ChosenX),
                    ..
                }
            )]
        ));
        assert!(matches!(
            vizier_content_magic::decode_created_replacement(&ability.program),
            Some(vizier_content_magic::CreatedReplacement::LibrarySelectionDraw { .. })
        ));
    }

    #[test]
    fn nearby_draw_replacement_wording_fails_closed() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Near Lamp","layout":"normal","mana_cost":"{10}","type_line":"Artifact","oracle_text":"{X}, {T}: The next time you would draw a card this turn, draw two cards instead."}"#;
        assert!(
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"),)
                .is_err()
        );
    }

    #[test]
    fn outside_game_draw_replacement_compiles_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000184","name":"Generic Ring","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"{5}, {T}, Exile this artifact: The next time you would draw a card this turn, instead put a card you own from outside the game into your hand."}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("outside-game replacement");
        let [ability] = compiled.abilities.as_slice() else {
            panic!("one ability");
        };
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::ReplacementEffect(
                ReplacementEffectSpec::OutsideGameCardDraw { .. }
            )]
        ));
        assert!(matches!(
            vizier_content_magic::decode_created_replacement(&ability.program),
            Some(vizier_content_magic::CreatedReplacement::OutsideGameCardDraw)
        ));
    }
}
