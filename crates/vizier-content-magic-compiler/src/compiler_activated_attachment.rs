#[cfg(test)]
pub(super) mod tests {
    use crate::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate};

    pub(crate) fn aura_reattachment_activation_uses_a_creature_target() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008702",
            "name": "Generic Reattaching Aura",
            "layout": "normal",
            "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\n{1}{W}: Attach this Aura to target creature.",
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);

        let compiled = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
            .expect("Aura reattachment activation");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("reattachment");
        let AbilityAst::ActivatedEffects {
            activation,
            targets,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("activated effects");
        };
        assert_eq!(
            activation.mana_cost,
            Some(crate::ManaCostExpr {
                symbols: vec![
                    crate::ManaSymbol::Generic(1),
                    crate::ManaSymbol::Kind(crate::ManaKind::White),
                ],
            })
        );
        assert_eq!(
            targets[0].predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        );
        assert_eq!(
            effects.as_slice(),
            [EffectSpec::AttachSourceToTarget { optional: false }]
        );
    }
}
