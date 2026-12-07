#[cfg(test)]
use crate::EffectSpec;
use crate::ability_spec::mana_ability;
use crate::{AbilityAst, ManaColor, TokenSpec};

/// Treasure is a predefined artifact token. Its rules text belongs to the
/// token definition, so every creator receives the same executable ability.
pub(crate) fn token() -> TokenSpec {
    let colors = vec![
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    super::artifact_token("Treasure", mana_ability(None, true, true, colors, 1, true))
}

pub(crate) fn named(name: &str) -> Option<TokenSpec> {
    match name {
        "Treasure" => Some(token()),
        "Map" => {
            let mut activation = crate::ability_spec::ordinary_activation(
                crate::ManaCostExpr {
                    symbols: vec![crate::ManaSymbol::Generic(1)],
                },
                true,
            );
            activation.source_disposition = crate::ActivationSourceDisposition::Sacrifice;
            activation.timing = crate::ActivationTiming::Sorcery;
            Some(map(activation))
        }
        "Powerstone" => Some(powerstone()),
        _ => None,
    }
}

pub(crate) fn powerstone() -> TokenSpec {
    let mut ability = mana_ability(None, true, false, vec![ManaColor::Colorless], 1, false);
    let AbilityAst::ActivatedEffects { activation, .. } = &mut ability else {
        unreachable!("fixed mana is an activated ability");
    };
    activation.mana_spend_restrictions = vec![
        crate::ManaSpendRestrictionSpec::CastSpellWithPermanentTypeOrNonSpellCosts(
            crate::PermanentType::Artifact,
        ),
    ];
    super::artifact_token("Powerstone", ability)
}

pub(crate) fn map(activation: crate::ActivationSpec) -> TokenSpec {
    super::artifact_token(
        "Map",
        crate::compiler_explore_target::targeted(activation, Vec::new()).0,
    )
}

pub(crate) fn reminder_mechanic(
    clause: &str,
    source: &str,
    start: usize,
    mechanic: &'static str,
) -> &'static str {
    if mechanic == "object.endure"
        && source
            .get(start..)
            .and_then(|tail| tail.lines().next())
            .is_some_and(|line| line.contains("(Put "))
    {
        return "object.endure.reminder";
    }
    let mechanic = crate::compiler_bolster::reminder_mechanic(source, mechanic);
    let mechanic = crate::compiler_amass::reminder_mechanic(source, mechanic);
    let mechanic = crate::compiler_earthbend::reminder_mechanic(source, mechanic);
    let source_line = source
        .get(start..)
        .and_then(|tail| tail.lines().next())
        .unwrap_or_default();
    if mechanic == "keyword.fabricate" && source_line.contains("(When this creature enters,") {
        return "keyword.fabricate.reminder";
    }
    if mechanic == "object.adapt"
        && source_line.contains("(If this creature has no +1/+1 counters on it,")
    {
        return "object.adapt.reminder";
    }
    if mechanic == "object.populate"
        && source_line.contains("copy of a creature token you control.")
    {
        return "object.populate.reminder";
    }
    if mechanic == "object.saddle" && source_line.contains("(Tap any number of other creatures") {
        return "object.saddle.reminder";
    }
    if mechanic == "keyword.renown"
        && source_line.contains("(When this creature deals combat damage")
    {
        return "keyword.renown.reminder";
    }
    if mechanic == "object.monstrosity"
        && source_line.contains("(If this creature isn't monstrous,")
    {
        return "object.monstrosity.reminder";
    }
    if clause.contains("Treasure token") && source_line.contains("(It's an artifact with") {
        match mechanic {
            "object.create_token" => "object.create_token.treasure_reminder",
            "object.draw_then_create_token" => "object.draw_then_create_token.treasure_reminder",
            "object.amass" => "object.amass.treasure_reminder",
            "object.amass.reminder" => "object.amass.treasure_reminder.reminder",
            _ => mechanic,
        }
    } else {
        mechanic
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        PermanentType, ReminderPolicy, RulesTextRenderer, default_ruleset, draft_evidence,
        load_cardpack,
    };

    pub(crate) fn treasure_token_is_an_artifact_with_an_executable_mana_ability() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000911","name":"Any Treasure Maker","layout":"normal","type_line":"Creature — Human","oracle_text":"{2}, {T}, Pay 1 life: Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")","power":"1","toughness":"1"}"#;
        let card = crate::compile_oracle_fixture(source, &ruleset).expect("treasure source");
        assert_eq!(card.tokens.len(), 1);
        assert_eq!(
            card.tokens[0].spec.permanent_types,
            [PermanentType::Artifact]
        );
        assert_eq!(card.tokens[0].spec.subtypes, ["Treasure"]);
        assert_eq!(card.tokens[0].abilities.len(), 1);
        assert!(matches!(
            &card.tokens[0].abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, effects, .. }
                if activation.taps_source
                    && activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
                    && matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources { .. })])
        ));
        assert!(matches!(
            &card.abilities[0].ast,
            AbilityAst::ActivatedEffects { activation, additional_costs, effects, .. }
                if activation.taps_source
                    && activation.mana_cost.as_ref().is_some_and(|cost| cost.symbols == [crate::ManaSymbol::Generic(2)])
                    && matches!(additional_costs.as_slice(), [crate::AdditionalCostSpec::PayLife(_)])
                    && matches!(effects.as_slice(), [EffectSpec::CreateToken { .. }])
        ));
    }

    pub(crate) fn treasure_creation_and_draw_sequence_render_from_typed_tokens() {
        let ruleset = default_ruleset().expect("ruleset");
        for (id, oracle) in [
            (912, "Create a Treasure token."),
            (913, "Draw two cards. Create a Treasure token."),
        ] {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{id:012}"),
                "name": "Any Treasure Spell", "layout": "normal",
                "type_line": "Sorcery", "oracle_text": oracle,
            })
            .to_string();
            let compiled =
                crate::compile_oracle_fixture(&source, &ruleset).expect("treasure spell");
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let bytes =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let pack = load_cardpack(&bytes).expect("pack");
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            assert_eq!(
                report.blocks[0].plain_text(&pack.catalog).expect("text"),
                oracle
            );
        }
    }

    pub(crate) fn assigned_treasure_oracle_records_compile() {
        let ruleset = default_ruleset().expect("ruleset");
        for source in [
            r#"{"oracle_id":"184c763c-b52a-471c-bd87-d01729ebe5e4","name":"Glittermonger","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Elf Rogue","oracle_text":"{T}: Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")","power":"1","toughness":"4","keywords":["Treasure"]}"#,
            r#"{"oracle_id":"7c07970d-063a-44a1-9761-b80aafa90dac","name":"Stark Industries Executive","layout":"normal","mana_cost":"{R}","type_line":"Creature — Human Advisor","oracle_text":"{2}, {T}: Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")","power":"1","toughness":"2","keywords":["Treasure"]}"#,
            r#"{"oracle_id":"9a691e96-fb47-4c23-a063-3b287c51147b","name":"Treasure Dredger","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Rogue","oracle_text":"{1}, {T}, Pay 1 life: Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")","power":"2","toughness":"2","keywords":["Treasure"]}"#,
            r#"{"oracle_id":"6de8bdc0-9b2a-4105-bbac-d5a2f73f52dc","name":"Pirate's Prize","layout":"normal","mana_cost":"{3}{U}","type_line":"Sorcery","oracle_text":"Draw two cards. Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")","keywords":["Treasure"]}"#,
        ] {
            let compiled = crate::compile_oracle_fixture(source, &ruleset)
                .expect("assigned Treasure Oracle record");
            let evidence = draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
            let pack = load_cardpack(
                &crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact"),
            )
            .expect("pack");
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            let oracle: serde_json::Value = serde_json::from_str(source).expect("source JSON");
            assert_eq!(
                report.blocks[0]
                    .plain_text(&pack.catalog)
                    .expect("rendered text"),
                oracle["oracle_text"].as_str().expect("Oracle text"),
            );
        }
    }
}
