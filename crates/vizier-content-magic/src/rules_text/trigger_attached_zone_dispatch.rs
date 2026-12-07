fn render_attached_zone_trigger(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    Some(match mechanic {
        "trigger.attached_land_mana_ability" => attached::render_land_mana(catalog, ability),
        "trigger.attached_intervening_keyword_damage_removal" => {
            attached::render_keyword_removal(catalog, face, ability)
        }
        "trigger.attached_controller_resolution_payment_life" => {
            attached::render_payment_life(catalog, face, ability)
        }
        "trigger.attached_land_destroy_unless_paid" => {
            super::trigger_destroy_unless_paid_render::render_attached_land_destroy_unless_paid(
                catalog, face, ability,
            )
        }
        "permanent.attached_untap" => attached::render_untap(catalog, face, ability),
        "permanent.attached_untap_activation_limit" => {
            attached::render_untap(catalog, face, ability)
        }
        "trigger.attached_object_tapped_entry_untap" => {
            attached_entry_untap::render(catalog, ability)
        }
        "trigger.attached_land_death_owner_hand_return" => {
            attached_land_death_return::render(catalog, face, ability)
        }
        "trigger.attached_historic_departure_draw" | "trigger.attached_creature_dies_draw" => {
            attached_zone_draw::render(catalog, ability, mechanic)
        }
        "trigger.resolution_mandatory_creature_sacrifice" => {
            super::trigger_upkeep_creature_sacrifice_render::render(catalog, ability)
        }
        "trigger.attached_artifact_put_into_graveyard_returned_to_owner_hand"
        | "trigger.attached_creature_dies_returned_under_source_control"
        | "trigger.attached_land_dies_returned_to_owner_hand" => {
            attached_object_return::render(catalog, ability, mechanic)
        }
        "trigger.attached_creature_and_aura_return_next_end_step"
        | "trigger.attached_creature_returned_to_owner_battlefield"
        | "trigger.attached_creature_returned_to_owner_hand"
        | "trigger.attached_creature_returned_with_counter_under_source_control" => {
            super::trigger_attached_creature_return_render::render(catalog, ability, mechanic)
        }
        "trigger.attached_upkeep_return_creature_and_auras" => {
            attached_upkeep_object_return::render(catalog, ability, mechanic)
        }
        "object.create_copy_token" => {
            if ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::StepOrPhase
                    && trigger.subject == crate::TriggerSubject::AttachedObject
            }) {
                attached_step_copy_token::render(catalog, face, ability)
            } else if ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == TriggerEventKind::StepOrPhase)
            {
                cardpack::render_step_copy_entered_this_turn(catalog, ability)
            } else {
                cardpack::render_source_entry_copy_token(catalog, face, ability)
            }
        }
        _ => return None,
    })
}
