impl RulesTextRenderer<'_> {
    fn render_grant_keyword(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::continuous_render::render_grant_keyword(self.catalog, face, ability)?,
        })
    }
}

impl RulesTextRenderer<'_> {
    fn render_keyword_ability(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        Some(match mechanic {
            "card_flow.cycling" => self.render_cycling(canonical, ability),
            "card_flow.transmute" => self.render_transmute(canonical, ability),
            "card_flow.typecycling" => self.render_typecycling(canonical, ability),
            "keyword.blocked_defender_life_loss" => {
                self.render_action(canonical, ability, afflict_render::render)
            }
            "keyword.annihilator" => self.render_annihilator(canonical, ability),
            "keyword.attack_other_power" => self.render_battle_cry(canonical, ability),
            "keyword.bushido" => self.render_action(canonical, ability, bushido_render::render),
            "keyword.dethrone" => self.render_dethrone(canonical, ability),
            "keyword.enlist" => self.render_enlist(canonical, ability),
            "keyword.evolve" => self.render_evolve(canonical, ability),
            "keyword.exalted" => self.render_exalted(canonical, ability),
            "keyword.provoke" => self.render_provoke(canonical, ability),
            "keyword.extort" => self.render_extort(canonical, ability),
            "keyword.firebending" => self.render_firebending(canonical, ability),
            "keyword.opponents_attacked_pump" => self.render_melee(canonical, ability),
            "keyword.haunt" => self.render_action(canonical, ability, super::haunt_render::keyword),
            "haunt.death_destroy_create_token" => self.render_action(
                canonical,
                ability,
                super::haunt_render::destruction_token_payoff,
            ),
            "haunt.death_discard" => {
                self.render_action(canonical, ability, super::haunt_render::discard_payoff)
            }
            "haunt.entry_destroy" | "haunt.death_destroy" => {
                self.render_action(canonical, ability, super::haunt_render::payoff)
            }
            "keyword.increment" => self.render_increment(canonical, ability),
            "keyword.ingest" => self.render_action(canonical, ability, ingest_render::render),
            "keyword.myriad" => self.render_myriad(canonical, ability),
            "keyword.reinforce" => super::reinforce_render::render(
                self.catalog,
                ability,
                self.reminder_policy == ReminderPolicy::Standard,
            )
            .map(|tokens| RulesTextBlock {
                source: RulesTextBlockSource::Ability(canonical.id),
                tokens,
            }),
            "keyword.renown" | "keyword.renown.reminder" => {
                self.render_action(canonical, ability, renown_render::render)
            }
            "keyword.mentor" => self.render_mentor(canonical, ability),
            "keyword.training" => self.render_training(canonical, ability),
            "keyword.prowess" => self.render_prowess(canonical, ability),
            "trigger.attacking_token_batch_delayed_sacrifice" => {
                self.render_mobilize(canonical, ability)
            }
            _ => return None,
        })
    }
}
