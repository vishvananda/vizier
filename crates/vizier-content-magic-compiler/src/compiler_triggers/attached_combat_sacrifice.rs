//! An enchanted creature's combat damage makes the damaged player sacrifice.

use crate::{
    AbilityAst, PermanentType, ResolutionSacrificeChooser, ResolutionSacrificeOutcome,
    ResolutionSacrificeSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};

pub(crate) fn land_sacrifice() -> (AbilityAst, &'static str, &'static str) {
    let trigger = TriggerSpec {
        event: TriggerEventKind::Damage,
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        additional_events: Vec::new(),
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetSpecPredicate::Player),
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::AttachedCombatDamageRecipient,
        resolution_payment: None,
        resolution_sacrifice: Some(ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
            controller: TriggerPlayer::DefendingPlayer,
            chooser: ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: ResolutionSacrificeOutcome::Sacrificed,
        }),
    };
    (
        crate::ability_spec::trigger_ast(trigger, Vec::new()),
        "trigger.attached_combat_damage_player_sacrifices_land",
        "trigger.attached_combat_damage_land_sacrifice",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn destructive_urge_compiles_and_renders_without_card_dispatch() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let source = r#"{"oracle_id":"5ab62b09-1135-4d22-866b-3a0d64228bf9","name":"Destructive Urge","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature deals combat damage to a player, that player sacrifices a land of their choice.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("Destructive Urge should compile: {error:?}"));
        assert_eq!(compiled.abilities.len(), 2);
        let ability = &compiled.abilities[1];
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = &ability.ast
        else {
            panic!("triggered effects");
        };
        assert_eq!(trigger.event, TriggerEventKind::Damage);
        assert_eq!(
            trigger.subject,
            TriggerSubject::AttachedCombatDamageRecipient
        );
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        assert_eq!(trigger.object_filter, Some(TargetSpecPredicate::Player));
        assert!(effects.is_empty());
        let sacrifice = trigger
            .resolution_sacrifice
            .as_ref()
            .expect("land sacrifice choice");
        assert_eq!(
            sacrifice.predicate,
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land])
        );
        assert_eq!(sacrifice.controller, TriggerPlayer::DefendingPlayer);
        assert_eq!(sacrifice.chooser, ResolutionSacrificeChooser::Controller);
        assert_eq!(sacrifice.minimum, 1);
        assert_eq!(sacrifice.effect_on, ResolutionSacrificeOutcome::Sacrificed);
        assert_eq!(
            ability.mechanic_id,
            "trigger.attached_combat_damage_land_sacrifice"
        );
        assert_eq!(
            ability.syntax_form,
            "trigger.attached_combat_damage_player_sacrifices_land"
        );
        let linked_ruleset = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("Destructive Urge linked ruleset");
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked_ruleset)
            .expect("Destructive Urge catalog");
        if let Err(error) = crate::catalog_ability_shapes(&catalog) {
            let ability = match error {
                vizier_content_magic::ArtifactError::InvalidAbilityShape(index) => {
                    &catalog.abilities[index as usize]
                }
                _ => panic!("unexpected catalog validation error: {error:?}"),
            };
            let program = ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id));
            panic!("Destructive Urge ability shape: {error:?}; {ability:#?}; {program:#?}");
        }
        let compiled = vec![compiled];
        let evidence = crate::draft_evidence(&compiled).expect("Destructive Urge evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Destructive Urge artifact");
        let pack = crate::load_cardpack(&artifact).expect("Destructive Urge cardpack");
        if let Err(error) = crate::catalog_ability_shapes(&pack.catalog) {
            let ability = match error {
                vizier_content_magic::ArtifactError::InvalidAbilityShape(index) => {
                    &pack.catalog.abilities[index as usize]
                }
                _ => panic!("unexpected catalog validation error: {error:?}"),
            };
            panic!("Destructive Urge ability shape: {error:?}; {ability:#?}");
        }
        let card = &pack.catalog.cards[0];
        for face in &card.faces {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&pack.catalog)
                    .expect("plain rules text")
                    .contains("Whenever enchanted creature deals combat damage to a player, that player sacrifices a land of their choice.")
            );
        }
    }
}
