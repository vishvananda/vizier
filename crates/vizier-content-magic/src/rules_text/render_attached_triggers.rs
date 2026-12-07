impl RulesTextRenderer<'_> {
    fn render_attached_trigger(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        match mechanic {
            "trigger.attached_damage_sacrifice_aura" => self.render_action(
                canonical,
                ability,
                self::attached_damage_sacrifice_render::render,
            ),
            "trigger.attached_combat_damage_land_sacrifice" => self.render_action(
                canonical,
                ability,
                self::attached_combat_sacrifice_render::render,
            ),
            "trigger.aura_entry_attached_tap_power_damage" => self.render_action(
                canonical,
                ability,
                self::attached_entry_power_damage_render::render,
            ),
            "trigger.attached_blocked_power_damage" => self.render_action(
                canonical,
                ability,
                self::attached_blocked_power_damage_render::render,
            ),
            _ => self.render_bundle_or_rest(self.catalog, canonical, ability, mechanic),
        }
    }
}
