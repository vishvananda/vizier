//! Payment-color bindings on ordinary numeric consumers.
use crate::EffectSpec;
use vizier_rules::{ActionKind, Operation, Program, ProposalKind, Register};

/// Find the amount by its typed consumer, never by a coincidental constant.
pub(super) fn amount(program: &Program, effect: &EffectSpec) -> Option<Register> {
    amount_in(&program.operations, effect)
}

fn amount_in(operations: &[Operation], effect: &EffectSpec) -> Option<Register> {
    operations
        .iter()
        .find_map(|operation| match (effect, operation) {
            (
                EffectSpec::Primitive(crate::EffectPrimitive::Draw { .. }),
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs,
                },
            )
            | (
                EffectSpec::Primitive(crate::EffectPrimitive::DrawThenDiscardChosen {
                    only_if_drawn: false,
                    optional: false,
                    ..
                }),
                Operation::ApplyAction {
                    kind: ActionKind::DrawThenDiscardChosen,
                    inputs,
                    ..
                },
            ) => inputs.get(1).copied(),
            (
                EffectSpec::Primitive(crate::EffectPrimitive::MassDamage { .. }),
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs,
                },
            ) => inputs.last().copied(),
            (
                EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { .. }),
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs,
                },
            ) => inputs.get(2).copied(),
            (
                _,
                Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. },
            ) => amount_in(operations, effect),
            _ => None,
        })
}

pub(super) fn contributions(spec: &crate::AbilitySpec) -> Option<Vec<Program>> {
    let [EffectSpec::ManaColorsSpent { effect }, rest @ ..] = spec.effects.as_slice() else {
        return None;
    };
    matches!(
        effect.as_ref(),
        EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { .. })
    )
    .then_some(())?;
    let mut ordinary = spec.clone();
    ordinary.effects = rest.to_vec();
    Some(crate::compiler_continuous_effect::contributions(&ordinary))
}

#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{Operation, QueryKind};

    pub(crate) fn payment_consumers_compile_render_and_roundtrip_without_card_identity() {
        let ruleset = crate::default_ruleset().unwrap();
        for name in ["Generic Payment Reader", "Another Color Reader"] {
            for body in [
                "Draw X cards, where X is the number of colors of mana spent to cast this spell.",
                "Draw X cards, where X is the number of colors of mana spent to cast this spell. Then discard two cards.",
                "Put X +1/+1 counters on target creature, where X is the number of colors of mana spent to cast this spell. That creature gains trample until end of turn.",
                &format!(
                    "{name} deals X damage to each creature, where X is the number of colors of mana spent to cast this spell."
                ),
            ] {
                for labelled in [false, true] {
                    let text = if labelled {
                        format!("Converge — {body}")
                    } else {
                        body.to_owned()
                    };
                    let source = serde_json::json!({
                        "oracle_id": "00000000-0000-4000-8000-00000000cc01",
                        "name": name, "layout": "normal", "type_line": "Sorcery",
                        "mana_cost": "{3}", "oracle_text": text,
                    })
                    .to_string();
                    let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
                    assert!(compiled.abilities[0].program.operations.iter().any(|operation| matches!(operation,
                        Operation::Query { kind: QueryKind::SpellManaColorsSpent, inputs, .. } if inputs.is_empty())));
                    let evidence = crate::draft_evidence(&[compiled]).unwrap();
                    let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
                    let pack = crate::load_cardpack(&artifact).unwrap();
                    let report =
                        crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                            .render_card(pack.catalog.cards[0].id);
                    assert!(report.is_complete(), "{text}: {:?}", report.errors);
                    assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
                    assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
                }
            }
        }
    }

    pub(crate) fn entry_draw_captures_casting_predecessor_and_guards_discard_by_actual_draws() {
        let ruleset = crate::default_ruleset().unwrap();
        for subject in ["creature", "artifact"] {
            for labelled in [false, true] {
                let body = format!(
                    "When this {subject} enters, you may draw X cards, where X is the number of colors of mana spent to cast this spell. If you draw one or more cards this way, discard two cards."
                );
                let text = if labelled {
                    format!("Converge — {body}")
                } else {
                    body
                };
                let source = serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-00000000cc02",
                    "name": "Generic Color Observer", "layout": "normal", "mana_cost": "{3}",
                    "type_line": if subject == "creature" { "Creature" } else { "Artifact" },
                    "power": "1", "toughness": "3", "oracle_text": text,
                })
                .to_string();
                let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
                let linked =
                    crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
                let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
                let ability = &catalog.abilities[0];
                assert_eq!(
                    ability.trigger.as_ref().unwrap().captures,
                    [crate::TriggerCapture::ZoneChangePredecessor]
                );
                assert!(
                    ability
                        .traits
                        .contains(&crate::AbilityTrait::OptionalResolution)
                );
                let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(rendered.is_complete(), "{:?}", rendered.errors);
                assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
            }
        }
    }
}
