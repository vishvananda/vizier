#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        EffectSpec, PermanentType, TargetSpecPredicate, ZoneMoveDestination, compile_json_line,
        default_ruleset,
    };
    use vizier_rules::RegionKind;

    pub(crate) fn compiles_attached_object_owner_library_shuffle() {
        let card = crate::compiler_activated_tests::compile_activation_fixture(
            "Enchant creature\n{2}{U}: Shuffle enchanted creature into its owner's library.",
            "Enchantment — Aura",
        );
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("attached shuffle activation");
        assert_eq!(
            ability.spec.effects,
            [EffectSpec::Primitive(
                crate::EffectPrimitive::MoveAttachedObject {
                    policy: crate::MagicAttachedMovementPolicy {
                        tapped: false,
                        shuffle_library: true
                    },
                    destination: ZoneMoveDestination::OwnerRegion {
                        region: RegionKind::Library,
                        placement: crate::ZoneMovePlacement::Top,
                    },
                }
            )]
        );
    }

    pub(crate) fn compiles_aura_reattachment_with_attached_creature_exclusion() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000991","name":"Generic Moving Aura","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+2.\n{2}{U}: Attach this Aura to target creature other than enchanted creature.","keywords":["Enchant"]}"#;
        let compiled =
            compile_json_line(source, &ruleset).expect("Aura reattachment ability compiles");
        assert_eq!(
            compiled
                .abilities
                .iter()
                .map(|a| a.ordinal)
                .collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.targets.iter().any(|target| {
                    target.predicate
                        == TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                            PermanentType::Creature,
                        ])
                })
            })
            .expect("Aura reattachment target");
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                PermanentType::Creature
            ])
        );
        assert_eq!(
            ability.spec.effects,
            [EffectSpec::AttachSourceToTarget { optional: false }]
        );
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&compiled)).expect("draft evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&artifact).expect("artifact decode");
        assert_eq!(
            crate::encode_cardpack(&loaded).expect("artifact re-encode"),
            artifact
        );
        let creature = loaded
            .catalog
            .registries
            .card_types
            .id_for("Creature")
            .unwrap();
        assert!(
            loaded
                .catalog
                .abilities
                .iter()
                .any(|a| a.targets.iter().any(|t| t.predicate
                    == crate::TargetPredicate::PermanentTypesOtherThanAttachedObject(vec![
                        creature
                    ])))
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked rules");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        assert!(
            !catalog
                .abilities
                .iter()
                .any(|a| a.traits.contains(&crate::AbilityTrait::Equip))
        );
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Enchant creature\nEnchanted creature gets +1/+2.\n{2}{U}: Attach this Aura to target creature other than enchanted creature."
        );
    }
}
