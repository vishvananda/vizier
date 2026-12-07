//! Energy is a player counter, not mana or a counter on the entering object.

use crate::{AbilityAst, CounterKind, EffectSpec, PlayerCounterRecipients};

pub(crate) fn gain_then_exile_and_cast(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    source_entry_energy(vec![
        gain(amount),
        EffectSpec::ExileNonlandForEnergyCastFromHand,
    ])
}

fn source_entry_energy(effects: Vec<EffectSpec>) -> (AbilityAst, &'static str, &'static str) {
    (
        super::source_entry_trigger_ast(None, None, effects),
        "trigger.source_enters_energy",
        "trigger.source_entry_controller_energy",
    )
}

pub(crate) fn lower_composed(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters {
            counter: CounterKind::Energy,
            amount,
            recipients: PlayerCounterRecipients::AbilityController,
        }),
        EffectSpec::ExileNonlandForEnergyCastFromHand,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (spec.kind == crate::AbilityKind::Triggered && spec.targets.is_empty()).then_some(())?;
    let count = u32::try_from(*amount).ok().filter(|count| *count > 0)?;
    Some(vizier_content_magic::energy_cast::program(count))
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::ExileNonlandForEnergyCastFromHand) {
        return false;
    }
    hash.bytes(b"exile-nonland-energy-cast-from-hand-v1");
    true
}

pub(super) fn gain(amount: i64) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters {
        counter: CounterKind::Energy,
        amount,
        recipients: PlayerCounterRecipients::AbilityController,
    })
}

pub(crate) fn lower(effect: &EffectSpec) -> Option<vizier_rules::Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ApplyPlayerCounters {
        counter,
        amount,
        recipients: PlayerCounterRecipients::AbilityController,
    }) = effect
    else {
        return None;
    };
    let amount = u32::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    Some(crate::compiler_triggers::lowering::player_counter_program(
        *counter, amount,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn energy_cast_tail_compiles_as_one_conditioned_continuation_after_unconditional_gain()
     {
        let ruleset = crate::default_ruleset().unwrap();
        let oracle = "First strike\nWhen this creature enters, you get {E}{E} (two energy counters). Then if you cast it from your hand, exile cards from the top of your library until you exile a nonland card. You may cast that card by paying an amount of {E} equal to its mana value rather than paying its mana cost.";
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000008142", "name":"Generic Energy Caster", "layout":"normal",
            "mana_cost":"{1}{R}", "type_line":"Creature", "power":"2", "toughness":"1", "oracle_text":oracle,
            "keywords":["First strike"],
        }).to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        crate::catalog_ability_shapes(&catalog).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let decoded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(decoded.catalog, catalog);
        assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| ability.kind == crate::AbilityKind::Triggered)
            .unwrap();
        assert_eq!(
            ability.trigger.as_ref().unwrap().captures,
            [crate::TriggerCapture::SourceCastFromHand]
        );
        assert_eq!(
            catalog
                .program(ability.programs.resolution.unwrap())
                .unwrap(),
            &vizier_content_magic::energy_cast::program(2)
        );
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            oracle.replace(" (two energy counters)", "")
        );
    }

    pub(crate) fn energy_entry_compiles_renders_and_roundtrips_without_identity_dispatch() {
        let ruleset = crate::default_ruleset().unwrap();
        for count in [1, 2, 3, 5] {
            let oracle = format!(
                "When this creature enters, you get {}.",
                "{E}".repeat(count)
            );
            let printed = format!(
                "When this creature enters, you get {} (energy counters).",
                "{E}".repeat(count)
            );
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-000000008141",
                "name":"Generic Energy Subject", "layout":"normal", "mana_cost":"{1}{G}",
                "type_line":"Creature", "power":"2", "toughness":"3", "oracle_text":printed,
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            let ability = &card.abilities[0];
            let trigger = ability.spec.trigger.as_ref().expect("entry trigger");
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
            assert_eq!(ability.spec.effects, [gain(i64::try_from(count).unwrap())]);
            assert_eq!(
                ability.program,
                crate::compiler_triggers::lowering::player_counter_program(
                    CounterKind::Energy,
                    u32::try_from(count).unwrap(),
                )
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            crate::catalog_ability_shapes(&catalog).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let decoded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(decoded.catalog, catalog);
            assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
        }
    }
}
