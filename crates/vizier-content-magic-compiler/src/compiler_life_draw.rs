//! Composition for controller life gain followed by an unconditional draw.

use std::collections::BTreeSet;

use crate::{AbilityKind, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(super) fn lower_composed_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if !matches!(spec.kind, AbilityKind::Spell | AbilityKind::Activated)
        || !spec.targets.is_empty()
        || spec.duration.is_some()
    {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(count),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(amount) || *count != 1 {
        return None;
    }

    let player = Register::new(0, ValueType::Player);
    let life_amount = Register::new(1, ValueType::Int);
    let ability = Register::new(2, ValueType::Ability);
    let draw_count = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::LifeChangeProposal,
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: life_amount,
                value: *amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, life_amount],
            },
            Operation::ConstInt {
                out: draw_count,
                value: *count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, draw_count],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, EffectRecipient, EffectSpec, NumberExpr, ReminderPolicy, RulesTextRenderer,
        default_ruleset,
    };
    use vizier_rules::{Capability, Operation, ProposalKind};

    fn source(name: &str, type_line: &str, amount: i64) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000e501",
            "name": name,
            "layout": "normal",
            "mana_cost": "{2}{W}",
            "type_line": type_line,
            "oracle_text": format!("You gain {amount} life.\nDraw a card."),
        })
        .to_string()
    }

    pub(crate) fn life_gain_then_draw_compiles_and_renders_for_any_card_name() {
        let ruleset = default_ruleset().expect("ruleset");
        for (name, type_line, amount) in [
            ("Resupply", "Instant", 6),
            ("Revitalize", "Instant", 3),
            ("Ritual of Rejuvenation", "Instant", 4),
            ("Dosan's Oldest Chant", "Sorcery", 6),
            ("Generic Healing Draw", "Instant", 5),
        ] {
            let source = source(name, type_line, amount);
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("life and draw compile");
            assert_eq!(compiled.abilities.len(), 1, "{name}");
            let ability = &compiled.abilities[0];
            let AbilityAst::SpellEffects(spell) = &ability.ast else {
                panic!("{name}: {:?}", ability.ast);
            };
            assert_eq!(
                spell.effects,
                [
                    EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                        amount: NumberExpr::Constant(amount),
                        recipient: EffectRecipient::AbilityController,
                    }),
                    EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                        count: NumberExpr::Constant(1),
                        recipient: EffectRecipient::AbilityController,
                    }),
                ],
                "{name}"
            );
            let proposals = ability
                .program
                .operations
                .iter()
                .filter_map(|operation| match operation {
                    Operation::ProposeEvent { kind, .. } => Some(*kind),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                proposals,
                [ProposalKind::LifeChange, ProposalKind::Draw],
                "{name}"
            );
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::LifeChangeProposal)
            );
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::DrawProposal)
            );

            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("decoded artifact");
            assert_eq!(
                crate::encode_cardpack(&loaded).expect("encoded artifact"),
                bytes
            );
            let loaded_program = loaded.catalog.abilities[0]
                .programs
                .resolution
                .and_then(|id| loaded.catalog.program(id))
                .expect("resolution program");
            assert_eq!(loaded_program, &compiled.abilities[0].program);
            let catalog = crate::build_catalog(vec![compiled.clone()], &linked).expect("catalog");
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).expect("rules text"),
                format!("You gain {amount} life.\nDraw a card."),
                "{name}"
            );
        }
    }
}
