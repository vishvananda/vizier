//! Exact compiled shape of a creature's source-death draw trigger.

use std::collections::BTreeSet;

use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

/// A source-death trigger whose only resolution draws exactly one card for its controller.
#[must_use]
pub fn decode_dies_draw(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.traits != BTreeSet::from([AbilityTrait::TriggeredAbility])
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.additional_costs.is_empty()
        || ability.target_count_cost_increase.is_some()
        || ability.variable_mana_requirement.is_some()
        || ability.variable_mana_life_gain_bound.is_some()
        || ability.variable_maximum.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || ability.mode_choice.is_some()
        || !ability.captures.is_empty()
        || ability.link.is_some()
        || !ability.token_definitions.is_empty()
    {
        return false;
    }
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
    {
        return false;
    }
    let Some(resolution) = ability.programs.resolution else {
        return false;
    };
    ability.programs
        == AbilityPrograms {
            resolution: Some(resolution),
            ..AbilityPrograms::default()
        }
        && catalog
            .program(resolution)
            .is_some_and(|program| *program == crate::compiler_numeric::player_draw_trigger(1))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        CatalogRulesTextPolicy, ReminderPolicy, RulesTextRenderer, compile_catalog,
        compile_oracle_fixture, default_ruleset,
    };
    use serde_json::json;

    fn catalog(text: &str) -> DefinitionCatalog {
        let ruleset = default_ruleset().unwrap();
        let source = json!({
            "oracle_id": "00000000-0000-4000-8000-000000000e01",
            "name": "Generic Dying Drawer", "layout": "normal", "mana_cost": "{2}{U}",
            "type_line": "Creature — Wizard", "power": "2", "toughness": "2",
            "oracle_text": text,
        });
        let card = compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        compile_catalog(
            &ruleset,
            vec![card],
            None,
            CatalogRulesTextPolicy::AllowSyntheticOverlay,
        )
        .unwrap()
        .catalog
    }

    pub(crate) fn assert_dies_draw_compiles_renders_and_decodes_exactly() {
        let draw_catalog = catalog("When this creature dies, draw a card.");
        let face = &draw_catalog.faces[0];
        assert_eq!(face.abilities.len(), 1);
        assert!(decode_dies_draw(
            &draw_catalog,
            draw_catalog.ability(face.abilities[0]).unwrap()
        ));
        let rendered = RulesTextRenderer::new(&draw_catalog, ReminderPolicy::None)
            .render_card(draw_catalog.cards[0].id);
        assert!(rendered.errors.is_empty(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&draw_catalog).unwrap(),
            "When this creature dies, draw a card."
        );

        let other = catalog("When this creature dies, add {C}.");
        assert!(!decode_dies_draw(
            &other,
            other.ability(other.faces[0].abilities[0]).unwrap()
        ));
    }
}
