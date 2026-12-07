//! Dispatch rendering for Aura damage, draw and counter triggers.
use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextErrorKind, RulesTextToken,
    attached_land_counter, attached_upkeep_damage_owner, aura_damage_destroy,
    aura_upkeep_counter_damage_destroy, optional_damage_draw,
};

pub(super) fn render_attachment_damage_contract(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    Some(match mechanic {
        "trigger.attached_creature_upkeep_owner_damage" => {
            attached_upkeep_damage_owner::render(catalog, face, ability)
        }
        "trigger.attached_combat_sacrifice_destroy" => {
            aura_damage_destroy::render_combat_sacrifice_destroy(catalog, ability)
        }
        "trigger.aura_entry_target_player_sacrifice" => {
            aura_damage_destroy::render_entry_sacrifice(catalog, ability)
        }
        "trigger.attached_damage_destroy" => {
            aura_damage_destroy::render_attached_damage_destroy(catalog, ability)
        }
        "trigger.attached_upkeep_counter_power_damage_destroy" => {
            aura_upkeep_counter_damage_destroy::render(catalog, ability)
        }
        "trigger.attached_damage_optional_draw" => {
            optional_damage_draw::render_attached_damage(catalog, face, ability)
        }
        "trigger.attached_land_tap_source_counter_removal" => {
            attached_land_counter::render(catalog, face, ability)
        }
        _ => return None,
    })
}
