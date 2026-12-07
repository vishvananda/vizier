pub(super) fn handles(mechanic: &str) -> bool {
    matches!(
        mechanic,
        "trigger.attached_combat_opponent_keyword_until_end_of_turn"
            | "trigger.resolution_basic_land_sacrifice_untap"
            | "trigger.attached_death_aura_reincarnation"
            | "trigger.attached_combat_subject_controller_life_loss"
            | "trigger.attached_combat_damage_opponent_optional_draw"
            | "trigger.attached_combat_damage_player_optional_graveyard_return"
            | "trigger.attached_damage_return_creature_of_damaged_player"
            | "trigger.attached_combat_damage_basic_land_search"
            | "trigger.attached_controller_upkeep_source_counter_damage"
            | "trigger.attached_death_source_counter_damage_target"
            | "trigger.attached_death_source_damage_controller"
    )
}
