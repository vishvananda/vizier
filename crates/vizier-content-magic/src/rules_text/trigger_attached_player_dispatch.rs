fn render_attached_player(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    Some(match mechanic {
        "trigger.resolution_attached_player_and_controller_draw" => {
            attached_player_combat::render_end_step_draws(catalog, ability)
        }
        "trigger.attack_between_aura_controller_and_attached_player" => {
            attached_player_combat::render_attack_sacrifice(catalog, ability)
        }
        "trigger.resolution_attached_player_loses_life_controller_draws_and_gains_life" => {
            attached_player_combat::render_attack_life_draw_gain(catalog, ability)
        }
        "trigger.resolution_optional_attach_source_to_trigger_player" => {
            attached_player_combat::render_optional_attachment(catalog, ability)
        }
        _ => return None,
    })
}

