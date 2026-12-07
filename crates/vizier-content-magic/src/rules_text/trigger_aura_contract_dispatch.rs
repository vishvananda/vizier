use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextErrorKind, RulesTextToken,
};
use super::{
    attached_combat_draw, attached_combat_graveyard_return, attached_combat_keyword,
    attached_damage_bounce, attached_damage_control, attached_end_step_damage, aura_reincarnation,
};
use super::{attached_counter_damage, attached_search};

pub(super) fn render_aura_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    Some(match mechanic {
        "trigger.attached_end_step_damage_unless_attacked" => {
            attached_end_step_damage::render(catalog, face, ability)
        }
        "trigger.attached_creature_damage_control_recipient_while_source" => {
            attached_damage_control::render(catalog, face, ability)
        }
        "trigger.attached_death_aura_reincarnation" => aura_reincarnation::render(catalog, ability),
        "trigger.attached_combat_opponent_keyword_until_end_of_turn" => {
            attached_combat_keyword::render(catalog, face, ability)
        }
        "trigger.attached_combat_damage_opponent_optional_draw" => {
            attached_combat_draw::render(catalog, ability)
        }
        "trigger.attached_combat_damage_player_optional_graveyard_return" => {
            attached_combat_graveyard_return::render(catalog, ability)
        }
        "trigger.attached_damage_return_creature_of_damaged_player" => {
            attached_damage_bounce::render(catalog, ability)
        }
        "trigger.attached_combat_damage_basic_land_search" => {
            attached_search::render(catalog, ability)
        }
        "trigger.attached_controller_upkeep_source_counter_damage"
        | "trigger.attached_death_source_counter_damage_target"
        | "trigger.attached_death_source_damage_controller" => {
            attached_counter_damage::render(catalog, face, ability, mechanic)
        }
        _ => return None,
    })
}
