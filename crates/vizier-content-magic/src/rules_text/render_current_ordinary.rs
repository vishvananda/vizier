impl RulesTextRenderer<'_> {
    fn render_current_ordinary(
        &self,
        effective_name: crate::CardNameId,
        abilities: &[AbilityDefId],
        keywords: &[crate::KeywordAbilityId],
        substitutions: &[RulesTextSubstitution],
    ) -> CurrentRulesTextReport {
        let (leading_keywords, closing_keywords) =
            super::render_keyword_order::split_bound_keywords(self.catalog, keywords, abilities);
        let keywords = leading_keywords.as_slice();
        let protection_split = super::render_keyword_order::protection_keyword_split(
            self.catalog,
            keywords,
            abilities,
        );
        let leading = &keywords[..protection_split.unwrap_or(keywords.len())];
        let keyword_block_count = self.render_keywords(leading).len();
        let abilities_before_keywords =
            super::render_keyword_order::ability_precedes_intrinsic_keywords(
                self.catalog,
                keywords,
                abilities,
            );
        let mut report = CurrentRulesTextReport {
            blocks: Vec::new(),
            errors: Vec::new(),
        };
        for mut block in self.render_keywords(leading) {
            match self.apply_current_words(&mut block, effective_name, substitutions) {
                Ok(()) => report.blocks.push(block),
                Err(kind) => report.errors.push(CurrentRulesTextError {
                    ability: None,
                    kind,
                }),
            }
        }
        let mut grouped_land_mana = Vec::new();
        let mut grouped_composites = Vec::new();
        for ability_id in abilities {
            if grouped_composites.contains(ability_id) {
                continue;
            }
            let Some(ability) = self.catalog.ability(*ability_id) else {
                report.errors.push(CurrentRulesTextError {
                    ability: Some(*ability_id),
                    kind: RulesTextErrorKind::MissingAbility,
                });
                continue;
            };
            let Some(face) = self.ability_source(ability.owner) else {
                report.errors.push(CurrentRulesTextError {
                    ability: Some(*ability_id),
                    kind: RulesTextErrorKind::MissingFace,
                });
                continue;
            };
            if self.is_groupable_land_mana_ability(face, ability) {
                if grouped_land_mana.contains(ability_id) {
                    continue;
                }
                let group = abilities
                    .iter()
                    .copied()
                    .filter(|candidate| {
                        self.catalog.ability(*candidate).is_some_and(|definition| {
                            definition.owner == ability.owner
                                && self.is_groupable_land_mana_ability(face, definition)
                        })
                    })
                    .collect::<Vec<_>>();
                grouped_land_mana.extend(group.iter().copied());
                match land_mana_render::render_group(self, face, &group) {
                    Ok(mut block) => {
                        match self.apply_current_words(&mut block, effective_name, substitutions) {
                            Ok(()) => report.blocks.push(block),
                            Err(kind) => report.errors.push(CurrentRulesTextError {
                                ability: Some(*ability_id),
                                kind,
                            }),
                        }
                    }
                    Err(kind) => report.errors.push(CurrentRulesTextError {
                        ability: Some(*ability_id),
                        kind,
                    }),
                }
                continue;
            }
            if let Some(group) = self.composite_group(ability, abilities, &grouped_composites) {
                grouped_composites.extend(group.iter().copied());
                match self.render_ability_group(&group) {
                    Ok(mut block) => {
                        match self.apply_current_words(&mut block, effective_name, substitutions) {
                            Ok(()) => report.blocks.push(block),
                            Err(kind) => report.errors.push(CurrentRulesTextError {
                                ability: Some(*ability_id),
                                kind,
                            }),
                        }
                    }
                    Err(kind) => report.errors.push(CurrentRulesTextError {
                        ability: Some(*ability_id),
                        kind,
                    }),
                }
                continue;
            }
            if self.is_embedded_companion(face, ability) {
                continue;
            }
            self.append_current_block(
                self.render_ability(ability),
                *ability_id,
                effective_name,
                substitutions,
                &mut report,
            );
        }
        if let Some(split) = protection_split {
            for mut block in self.render_keywords(&keywords[split..]) {
                match self.apply_current_words(&mut block, effective_name, substitutions) {
                    Ok(()) => report.blocks.push(block),
                    Err(kind) => report.errors.push(CurrentRulesTextError {
                        ability: None,
                        kind,
                    }),
                }
            }
        }
        if self.interleave_current(
            abilities,
            keywords,
            effective_name,
            substitutions,
            &mut report,
        ) {
            // The source clause ordinals also order recipient rules text.
        } else if let Some(position) =
            super::render_keyword_position::position(self.catalog, abilities)
            && keyword_block_count > 0
            && report.blocks.len() >= keyword_block_count
        {
            let keyword_blocks = report
                .blocks
                .drain(..keyword_block_count)
                .collect::<Vec<_>>();
            let position = position.min(report.blocks.len());
            report.blocks.splice(position..position, keyword_blocks);
        } else if super::render_keyword_order::intrinsic_keywords_between_abilities(
            self.catalog,
            keywords,
            abilities,
        ) && report.blocks.len() == keyword_block_count + 2
        {
            let keyword_blocks = report
                .blocks
                .drain(..keyword_block_count)
                .collect::<Vec<_>>();
            report.blocks.splice(1..1, keyword_blocks);
        } else if abilities_before_keywords
            && keyword_block_count > 0
            && report.blocks.len() >= keyword_block_count
        {
            let keyword_blocks = report
                .blocks
                .drain(..keyword_block_count)
                .collect::<Vec<_>>();
            report.blocks.extend(keyword_blocks);
        }
        self.restore_split_second_order(
            keywords,
            abilities,
            &mut report.blocks,
            Some((effective_name, substitutions)),
        );
        report
            .blocks
            .extend(self.render_keywords(&closing_keywords));
        self.place_current_backup_keywords(abilities, effective_name, substitutions, &mut report);
        report
    }
}
