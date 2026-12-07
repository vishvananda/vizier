//! Compose distributed counter payment, targeted mana, and the existing convert verb.
use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, ResolutionNumberExpression,
    ResourceRecipient,
};

pub(crate) fn produce_then_convert(
    mut activation: crate::ActivationSpec,
    additional: Vec<crate::AdditionalCostSpec>,
    target: crate::TargetSpecPredicate,
    color: crate::ManaColor,
    restriction: crate::ManaSpendRestrictionSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.mana_spend_restrictions = vec![restriction];
    let mut ast = crate::ability_spec::activated_effects(
        activation,
        vec![crate::ability_spec::one(target)],
        vec![
            EffectSpec::Primitive(EffectPrimitive::ProduceResources {
                choices: vec![vec![color]],
                recipient: ResourceRecipient::TargetPlayer,
                stored_kind: None,
                dynamic_count: Some(ResolutionNumberExpression::ActivationVariable { variable: 0 }),
                validation: false,
            }),
            EffectSpec::Transform {
                recipient: EffectRecipient::Source,
            },
        ],
        None,
    );
    if let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    {
        *additional_costs = additional;
    }
    (
        ast,
        "activated.remove_counters_mana_convert",
        "mana.target_counter_cost_convert",
    )
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != crate::AbilityKind::Activated
        || spec.targets != vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)]
    {
        return None;
    }
    let [crate::AdditionalCostSpec::RemoveCounters { .. }] = spec.additional_costs.as_slice()
    else {
        return None;
    };
    let [
        EffectSpec::Primitive(EffectPrimitive::ProduceResources {
            choices,
            recipient: ResourceRecipient::TargetPlayer,
            stored_kind: None,
            dynamic_count: Some(ResolutionNumberExpression::ActivationVariable { variable: 0 }),
            validation: false,
        }),
        EffectSpec::Transform {
            recipient: EffectRecipient::Source,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [outputs] = choices.as_slice() else {
        return None;
    };
    let [color] = outputs.as_slice() else {
        return None;
    };
    Some(vizier_content_magic::counter_mana_convert_program::program(
        *color,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn distributed_counter_mana_conversion_compiles_renders_and_round_trips() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000a163",
            "name": "Generic, Front // Generic, Back", "layout": "transform",
            "card_faces": [
                {"name": "Generic, Front", "type_line": "Artifact Creature — Robot", "power": "3", "toughness": "4",
                 "oracle_text": "Remove one or more +1/+1 counters from among artifacts you control: Target player adds that much {C}. This mana can't be spent to cast nonartifact spells. Convert Generic."},
                {"name": "Generic, Back", "type_line": "Artifact — Vehicle", "power": "3", "toughness": "4", "oracle_text": "Living metal"}
            ],
        }).to_string();
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &rules).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let card = &loaded.catalog.cards[0];
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_face(card.id, card.faces[0]);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&loaded.catalog).unwrap(),
            "Remove one or more +1/+1 counters from among artifacts you control: Target player adds that much {C}. This mana can't be spent to cast nonartifact spells. Convert Generic."
        );
    }
}
