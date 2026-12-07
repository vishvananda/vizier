//! The printed kicker cost is a casting option, not a spell effect.

use crate::{AbilityAst, EffectCondition, EffectRecipient, EffectSpec, NumberExpr};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(crate) fn draw_instead(ordinary: u32, kicked: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::Conditional {
                condition: EffectCondition::SpellWasKicked,
                effect: Box::new(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(i64::from(kicked)),
                    recipient: EffectRecipient::AbilityController,
                })),
                otherwise: Some(Box::new(EffectSpec::Primitive(
                    crate::EffectPrimitive::Draw {
                        count: NumberExpr::Constant(i64::from(ordinary)),
                        recipient: EffectRecipient::AbilityController,
                    },
                ))),
            }],
            None,
        ),
        "spell.kicker_draw_instead",
        "spell.kicker_draw_instead",
    )
}

pub(super) fn lower_draw(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SpellWasKicked,
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let draw_count = |effect: &EffectSpec| match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(count),
            recipient: EffectRecipient::AbilityController,
        }) if *count > 0 => Some(*count),
        _ => None,
    };
    let kicked = draw_count(effect)?;
    let ordinary = draw_count(otherwise)?;
    let player = Register::new(0, ValueType::Player);
    let condition = Register::new(1, ValueType::Bool);
    let count = Register::new(2, ValueType::Int);
    let draw = |amount| {
        vec![
            Operation::ConstInt {
                out: count,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, count],
            },
        ]
    };
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DrawProposal]),
        operations: vec![
            Operation::Query {
                out: condition,
                kind: QueryKind::SpellWasKicked,
                inputs: Vec::new(),
            },
            Operation::If {
                condition,
                then_operations: draw(kicked),
                else_operations: draw(ordinary),
            },
            Operation::Return,
        ],
    })
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.kicker.mana",
            mechanic: "casting.kicker",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
        }])
        .expect("kicker frame registration has fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_cost_registry())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_kicker_contract() {
        crate::compiler_squad::tests::printed_costs_compile_render_and_roundtrip_and_refuse_mutants(
        );
        kicker_cards_compile_from_oracle_and_render_without_card_identity();
    }

    fn kicker_cards_compile_from_oracle_and_render_without_card_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (oracle, type_line, stats) in [
            (
                "Kicker {2}{G}\nWhen this creature enters, if it was kicked, draw two cards.",
                "Creature — Human Druid",
                r#", "power":"1", "toughness":"4""#,
            ),
            (
                "Kicker {4}{G}\nWhen this creature enters, if it was kicked, you gain 10 life.",
                "Creature — Centaur Druid",
                r#", "power":"2", "toughness":"3""#,
            ),
            (
                "Kicker {1}{G}\nWhen this creature enters, if it was kicked, destroy target land.",
                "Creature — Human Wizard",
                r#", "power":"1", "toughness":"4""#,
            ),
            (
                "Kicker {2}{U}\nDraw two cards. If this spell was kicked, draw three cards instead.",
                "Sorcery",
                "",
            ),
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000000333","name":"Generic Kicker Source","layout":"normal","mana_cost":"{{2}}{{G}}","type_line":"{type_line}","oracle_text":"{}","keywords":["Kicker"]{stats}}}"#,
                oracle.replace('\n', "\\n"),
            );
            let compiled = crate::compile_json_line(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{oracle}: {error:?}"));
            assert!(compiled.kicker_costs[0].is_some());
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("valid ability");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{}: {:?}", oracle, rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
        }
    }
}
