use crate::{
    AbilityAst, AbilityZone, EffectPlayer, EffectSpec, ObjectSetSelector, PermanentType,
    ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer, ZoneMoveDestination,
};

#[derive(Clone, Copy)]
pub(crate) enum HandCardType {
    BasicLand,
    Permanent,
}

pub(crate) fn optional_hand_permanent(
    mut activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    card_type: HandCardType,
    subtype: &str,
) -> (AbilityAst, &'static str, &'static str) {
    let required_subtypes = vec![subtype.to_owned()];
    let permanent_types = match card_type {
        HandCardType::BasicLand => vec![PermanentType::Land],
        HandCardType::Permanent => Vec::new(),
    };
    let predicate = match card_type {
        HandCardType::BasicLand => TargetSpecPredicate::ZoneCards {
            zone: AbilityZone::Hand,
            card_types: permanent_types.clone(),
            required_supertypes: vec!["Basic".to_owned()],
            required_subtypes: required_subtypes.clone(),
        },
        HandCardType::Permanent => TargetSpecPredicate::ZonePermanentCards {
            zone: AbilityZone::Hand,
            required_subtypes: required_subtypes.clone(),
        },
    };
    activation.resolution_object_choice = Some(Box::new(ResolutionObjectChoiceSpec {
        predicate,
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    }));
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::MoveObjectSet {
                    choice: vizier_content_text::effect::ObjectSetChoice::All,
                    selection: crate::MagicMovementSetSelection {
                        selector: ObjectSetSelector {
                            color: None,
                            color_negated: false,
                            region: vizier_rules::RegionKind::Hand,
                            region_owner: Some(EffectPlayer::AbilityController),
                            permanent_types,
                            controller: None,
                            owner: None,
                            required_subtypes,
                            excluded_subtypes: Vec::new(),
                            excluded_keywords: Vec::new(),
                            nontoken: false,
                            tapped: None,
                            tap_history: crate::ObjectSetTapHistory::Any,
                            original_expansion: None,
                            exclude_source: false,
                        },
                        object_owner: None,
                    },
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                },
            )],
            duration: None,
        },
        "activated.optional_hand_permanent_to_battlefield",
        "zone.optional_hand_card_to_battlefield",
    )
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod tests {
    use crate::{AbilityZone, CatalogRulesTextPolicy, ReminderPolicy, RulesTextRenderer};

    #[test]
    fn optional_hand_permanent_uses_all_magic_permanent_types() {
        let oracle_text = "{3}: You may put a Minotaur permanent card from your hand onto the battlefield.\n{W}: Target Minotaur gains protection from blue until end of turn.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000e001",
            "name": "Generic Minotaur Aid",
            "layout": "normal",
            "type_line": "Artifact",
            "oracle_text": oracle_text,
        })
        .to_string();
        let rules = crate::default_ruleset().unwrap();
        let typed = crate::compile_oracle_fixture(&source, &rules).unwrap();
        // The fixed-color grant links a child program in addition to the two printed abilities.
        assert_eq!(typed.abilities.len(), 3);

        let catalog = crate::compile_catalog(
            &rules,
            vec![typed],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        let choice = catalog
            .abilities
            .iter()
            .find_map(|ability| ability.resolution_object_choice.as_ref())
            .unwrap();
        let vizier_content_magic::TargetPredicate::ZoneCards {
            zone: AbilityZone::Hand,
            card_types,
            required_supertypes,
            required_subtypes,
        } = &choice.predicate
        else {
            panic!("hand card predicate");
        };
        assert_eq!(
            card_types.len(),
            vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.len()
        );
        for name in vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES {
            assert!(card_types.contains(&catalog.registries.card_types.id_for(name).unwrap()));
        }
        assert!(required_supertypes.is_empty());
        assert_eq!(
            required_subtypes,
            &[catalog.registries.subtypes.id_for("Minotaur").unwrap()]
        );
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle_text);
    }
}
