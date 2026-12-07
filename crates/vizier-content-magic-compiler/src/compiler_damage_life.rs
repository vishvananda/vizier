//! Fixed target damage followed by independently specified controller life gain.

use crate::ability_spec::{one, spell_effects};
use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate};

pub(crate) fn spell(
    target: TargetSpecPredicate,
    damage: i64,
    life: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(damage),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(life),
                    recipient: EffectRecipient::AbilityController,
                }),
            ],
            None,
        ),
        "spell.ordered_effects",
        "damage.targeted_and_controller_life_gain",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{Operation, ProposalKind};

    pub(crate) fn fixed_damage_and_life_compile_round_trip_and_render() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (name, kind, damage, life, target) in [
            ("Generic Drain", "Instant", 3, 3, "any target and you gain"),
            ("Other Drain", "Sorcery", 5, 2, "any target and you gain"),
            ("Generic Spark", "Instant", 1, 7, "any target and you gain"),
            (
                "Generic Legacy Drain",
                "Sorcery",
                2,
                4,
                "target player or planeswalker. You gain",
            ),
        ] {
            let oracle = format!("{name} deals {damage} damage to {target} {life} life.");
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000e649",
                "name": name, "layout": "normal", "type_line": kind,
                "mana_cost": "{B}", "oracle_text": oracle,
            });
            let compiled =
                crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("compile");
            assert_eq!(compiled.abilities.len(), 1);
            assert_eq!(
                compiled.abilities[0].spec.effects,
                [
                    EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                        kind: (),
                        amount: NumberExpr::Constant(damage),
                        recipient: EffectRecipient::Target
                    }),
                    EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                        amount: NumberExpr::Constant(life),
                        recipient: EffectRecipient::AbilityController
                    }),
                ]
            );
            let proposals = compiled.abilities[0]
                .program
                .operations
                .iter()
                .filter_map(|op| {
                    if let Operation::ProposeEvent { kind, .. } = op {
                        Some(*kind)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(proposals, [ProposalKind::Damage, ProposalKind::LifeChange]);
            let evidence =
                crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes = crate::compile_oracle_fixture_artifact(&source.to_string(), &evidence)
                .expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("decode");
            assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&loaded.catalog).expect("render"),
                oracle
            );
        }
    }
}
