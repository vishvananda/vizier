use super::{
    CardDefId, ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextRenderer, RulesTextToken, casting_restriction_text, coverage,
};

impl RulesTextRenderer<'_> {
    fn render_exact_source(&self, card_id: CardDefId) -> RulesTextRenderReport {
        let Some(text) = self
            .source
            .and_then(|source| source.text_for_card(self.catalog, card_id))
        else {
            return coverage::card_error(card_id, RulesTextErrorKind::MissingSourceText);
        };
        RulesTextRenderReport {
            blocks: if text.is_empty() {
                Vec::new()
            } else {
                vec![RulesTextBlock {
                    source: RulesTextBlockSource::ExactSource(card_id),
                    tokens: vec![RulesTextToken::Text(text.to_owned())],
                }]
            },
            errors: Vec::new(),
        }
    }

    fn render_source_ordered_face(
        &self,
        card_id: CardDefId,
        face: crate::AbilitySource<'_>,
        definition: &crate::FaceDefinition,
        keywords: &[crate::KeywordAbilityId],
        report: &mut RulesTextRenderReport,
    ) -> bool {
        let Some(groups) = crate::rules_text::render_keyword_interleave::groups(
            self.catalog,
            face.abilities,
            &definition.keywords,
            &definition.keyword_ordinals,
            keywords,
        ) else {
            return false;
        };
        let keyword_blocks = groups
            .into_iter()
            .flat_map(|(ordinal, group)| {
                self.render_keywords(&group)
                    .into_iter()
                    .map(move |block| (ordinal, block))
            })
            .collect();
        let prefix_len = report.blocks.len();
        let error_len = report.errors.len();
        self.render_face_abilities(card_id, face, report);
        if crate::rules_text::render_keyword_interleave::interleave(
            self.catalog,
            &mut report.blocks,
            prefix_len,
            keyword_blocks,
        ) {
            true
        } else {
            report.blocks.truncate(prefix_len);
            report.errors.truncate(error_len);
            false
        }
    }

    fn render_casting_restrictions(
        card: &crate::CardDefinition,
        report: &mut RulesTextRenderReport,
    ) {
        report
            .blocks
            .extend(card.casting_restrictions.iter().map(|restriction| {
                let tokens = if *restriction
                    == crate::CardCastingRestriction::NoPermanentNamedOnBattlefield
                {
                    vec![
                        RulesTextToken::Text(
                            "Cast this spell only if no permanents named ".to_owned(),
                        ),
                        RulesTextToken::CardName(card.name),
                        RulesTextToken::Text(" are on the battlefield.".to_owned()),
                    ]
                } else {
                    vec![RulesTextToken::Text(
                        casting_restriction_text(*restriction).to_owned(),
                    )]
                };
                RulesTextBlock {
                    source: RulesTextBlockSource::CastingRestriction(*restriction),
                    tokens,
                }
            }));
    }

    #[must_use]
    pub fn render_card(&self, card_id: CardDefId) -> RulesTextRenderReport {
        let Some(card) = self.catalog.card(card_id) else {
            return coverage::card_error(card_id, RulesTextErrorKind::MissingCard);
        };
        if card.layout == crate::Layout::Split && self.reminder_policy != ReminderPolicy::Source {
            self.begin_render();
            return super::super::render_split::render(self, card);
        }
        self.render_face(card_id, card.default_face)
    }

    #[must_use]
    pub fn render_face(
        &self,
        card_id: CardDefId,
        face_id: crate::FaceDefId,
    ) -> RulesTextRenderReport {
        let mut report = self.render_face_inner(card_id, face_id);
        self.place_casting_target_restriction(&mut report);
        report
    }

    fn place_casting_target_restriction(&self, report: &mut RulesTextRenderReport) {
        let Some(restriction) = report.blocks.iter().position(|block| {
            matches!(
                block.source,
                RulesTextBlockSource::CastingRestriction(
                    crate::CardCastingRestriction::NoUntappedPermanentTargets
                        | crate::CardCastingRestriction::NoUntappedCreatureTargets,
                )
            )
        }) else {
            return;
        };
        let Some(enchant) = report.blocks.iter().position(|block| {
            let RulesTextBlockSource::Ability(id) = block.source else {
                return false;
            };
            self.catalog
                .ability(id)
                .is_some_and(|ability| ability.traits.contains(&crate::AbilityTrait::AuraSpell))
        }) else {
            return;
        };
        let block = report.blocks.remove(restriction);
        let enchant = enchant - usize::from(restriction < enchant);
        report.blocks.insert(enchant + 1, block);
    }

    fn render_face_inner(
        &self,
        card_id: CardDefId,
        face_id: crate::FaceDefId,
    ) -> RulesTextRenderReport {
        self.begin_render();
        let Some(card) = self.catalog.card(card_id) else {
            return coverage::card_error(card_id, RulesTextErrorKind::MissingCard);
        };
        if card.layout == crate::Layout::Split
            && card.faces.get(2) == Some(&face_id)
            && self.reminder_policy != ReminderPolicy::Source
        {
            return super::super::render_split::render(self, card);
        }
        if self.reminder_policy == ReminderPolicy::Source {
            return self.render_exact_source(card_id);
        }
        if self.catalog.dungeons.contains_key(&card_id) {
            return self.render_dungeon(card_id, face_id);
        }
        if !card.faces.contains(&face_id) {
            return coverage::card_error(card_id, RulesTextErrorKind::MissingFace);
        }
        let Some(face) = self.ability_source(crate::AbilityOwner::Face(face_id)) else {
            return coverage::card_error(card_id, RulesTextErrorKind::MissingFace);
        };
        let Some(face_definition) = self.catalog.face(face_id) else {
            return coverage::card_error(card_id, RulesTextErrorKind::MissingFace);
        };
        let (leading_keywords, closing_keywords) =
            crate::rules_text::render_keyword_order::split_bound_keywords(
                self.catalog,
                &face_definition.keywords,
                face.abilities,
            );
        let keywords = leading_keywords.as_slice();
        let mut report = RulesTextRenderReport {
            blocks: Vec::new(),
            errors: Vec::new(),
        };
        Self::render_casting_restrictions(card, &mut report);
        crate::rules_text::prototype_render::append(
            self.catalog,
            card_id,
            self.reminder_policy,
            &mut report,
        );
        super::gift::append(
            self.catalog,
            face_definition,
            self.reminder_policy,
            &mut report,
        );
        match super::buyback::block(self.catalog, face_definition, self.reminder_policy) {
            Ok(Some(block)) => report.blocks.push(block),
            Ok(None) => {}
            Err(kind) => report.errors.push(super::RulesTextError {
                card: card_id,
                ability: None,
                mechanic: Some("keyword.buyback".to_owned()),
                kind,
            }),
        }
        match super::kicker::block(self.catalog, face_definition, self.reminder_policy) {
            Ok(Some(block)) => report.blocks.push(block),
            Ok(None) => {}
            Err(kind) => report.errors.push(super::RulesTextError {
                card: card_id,
                ability: None,
                mechanic: Some("keyword.kicker".to_owned()),
                kind,
            }),
        }
        crate::rules_text::sneak_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::mutate_render::append_cost(self.catalog, face_id, &mut report);
        if self.render_source_ordered_face(card_id, face, face_definition, keywords, &mut report) {
            // Printed ordinals order supported source clauses.
        } else if let Some(position) =
            crate::rules_text::render_keyword_position::position(self.catalog, face.abilities)
        {
            let start = report.blocks.len();
            self.render_face_abilities(card_id, face, &mut report);
            let position = start + position.min(report.blocks.len() - start);
            report
                .blocks
                .splice(position..position, self.render_keywords(keywords));
        } else {
            let keywords_between_abilities =
                crate::rules_text::render_keyword_order::intrinsic_keywords_between_abilities(
                    self.catalog,
                    keywords,
                    face.abilities,
                );
            let abilities_before_keywords =
                crate::rules_text::render_keyword_order::ability_precedes_intrinsic_keywords(
                    self.catalog,
                    keywords,
                    face.abilities,
                );
            let protection_split =
                crate::rules_text::render_keyword_order::protection_keyword_split(
                    self.catalog,
                    keywords,
                    face.abilities,
                );
            if let Some(split) = protection_split {
                report
                    .blocks
                    .extend(self.render_keywords(&keywords[..split]));
                self.render_face_abilities(card_id, face, &mut report);
                report
                    .blocks
                    .extend(self.render_keywords(&keywords[split..]));
            } else if keywords_between_abilities {
                let start = report.blocks.len();
                self.render_face_abilities(card_id, face, &mut report);
                let keyword_blocks = self.render_keywords(keywords);
                if report.blocks.len() == start + 2 {
                    report.blocks.splice((start + 1)..=start, keyword_blocks);
                } else {
                    report.blocks.extend(keyword_blocks);
                }
                crate::rules_text::escape_render::append(
                    self.catalog,
                    face_id,
                    self.reminder_policy == ReminderPolicy::Standard,
                    &mut report,
                );
                crate::rules_text::disturb_render::append(self.catalog, face_id, &mut report);
                crate::rules_text::converted_cast_render::append(
                    self.catalog,
                    face_id,
                    &mut report,
                );
                crate::rules_text::flashback_render::append(self.catalog, face_id, &mut report);
                crate::rules_text::harmonize_render::append(self.catalog, face_id, &mut report);
                crate::rules_text::freerunning_render::append(self.catalog, face_id, &mut report);
                crate::rules_text::prowl_render::append(self.catalog, face_id, &mut report);
                crate::rules_text::spectacle_render::append(self.catalog, face_id, &mut report);
                crate::rules_text::mayhem_render::append(self.catalog, face_id, &mut report);
                append_graveyard_discard(face_definition, &mut report);
                super::adventure_render::append(self, card_id, card, face_id, &mut report);
                report
                    .blocks
                    .extend(self.render_keywords(&closing_keywords));
                super::buyback_convoke_order::place_after_convoke(
                    self.catalog,
                    face_definition,
                    &mut report.blocks,
                );
                self.restore_split_second_order(keywords, face.abilities, &mut report.blocks, None);
                return report;
            }
            if protection_split.is_none() && abilities_before_keywords {
                self.render_face_abilities(card_id, face, &mut report);
            }
            if protection_split.is_none() {
                report.blocks.extend(self.render_keywords(keywords));
                if !abilities_before_keywords {
                    self.render_face_abilities(card_id, face, &mut report);
                }
            }
        }
        crate::rules_text::escape_render::append(
            self.catalog,
            face_id,
            self.reminder_policy == ReminderPolicy::Standard,
            &mut report,
        );
        crate::rules_text::disturb_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::converted_cast_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::flashback_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::harmonize_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::freerunning_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::prowl_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::spectacle_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::mayhem_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::splice_render::append(self.catalog, face_id, &mut report);
        crate::rules_text::mutate_render::append_permission(self.catalog, face_id, &mut report);
        append_graveyard_discard(face_definition, &mut report);
        super::adventure_render::append(self, card_id, card, face_id, &mut report);
        super::buyback_convoke_order::place_after_convoke(
            self.catalog,
            face_definition,
            &mut report.blocks,
        );
        self.restore_bestow_keyword_order(face_id, &mut report);
        self.restore_split_second_order(keywords, face.abilities, &mut report.blocks, None);
        report
            .blocks
            .extend(self.render_keywords(&closing_keywords));
        self.place_backup_keywords(face.abilities, &mut report.blocks);
        crate::rules_text::commander::append(card, &mut report);
        crate::rules_text::deck_copies_render::append(card, &mut report);
        report
    }
}

fn append_graveyard_discard(face: &crate::FaceDefinition, report: &mut RulesTextRenderReport) {
    if let Some(count) = face.graveyard_discard_permission {
        let cards = match count {
            crate::GraveyardDiscard::One => "a card",
            crate::GraveyardDiscard::Two => "two cards",
        };
        report.blocks.push(super::RulesTextBlock {
            source: super::RulesTextBlockSource::GraveyardDiscard(face.id),
            tokens: vec![super::RulesTextToken::Text(format!(
                "You may cast this card from your graveyard by discarding {cards} in addition to paying its other costs."
            ))],
        });
    }
}
