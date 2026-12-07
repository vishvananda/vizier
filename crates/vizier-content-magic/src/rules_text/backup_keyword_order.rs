//! Preserve the semantic printed position of keywords relative to each backup.
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderer};
use crate::{AbilityDefId, KeywordAbilityId, StaticOperation};
use std::collections::BTreeMap;

impl RulesTextRenderer<'_> {
    pub(super) fn place_current_backup_keywords(
        &self,
        abilities: &[AbilityDefId],
        effective_name: crate::CardNameId,
        substitutions: &[super::RulesTextSubstitution],
        report: &mut super::CurrentRulesTextReport,
    ) {
        if self.place_backup_keywords(abilities, &mut report.blocks) {
            report.blocks.retain_mut(|block| {
                if matches!(block.source, RulesTextBlockSource::IntrinsicKeywords(_))
                    && let Err(kind) =
                        self.apply_current_words(block, effective_name, substitutions)
                {
                    report.errors.push(super::CurrentRulesTextError {
                        ability: None,
                        kind,
                    });
                    return false;
                }
                true
            });
        }
    }

    pub(super) fn place_backup_keywords(
        &self,
        abilities: &[AbilityDefId],
        blocks: &mut Vec<RulesTextBlock>,
    ) -> bool {
        let backups = abilities
            .iter()
            .filter_map(|id| {
                let ability = self.catalog.ability(*id)?;
                crate::backup::decode_resolution(
                    self.catalog.program(ability.programs.resolution?)?,
                )?;
                Some(ability)
            })
            .collect::<Vec<_>>();
        if backups.is_empty() {
            return false;
        }
        let mut positions = BTreeMap::<Option<AbilityDefId>, Vec<KeywordAbilityId>>::new();
        for block in blocks.iter() {
            let RulesTextBlockSource::IntrinsicKeywords(keywords) = &block.source else {
                continue;
            };
            for keyword in keywords {
                let after = backups.iter().filter(|backup| {
                    backup.programs.continuous.iter().any(|program| {
                        self.catalog.program(*program)
                            .and_then(|program| crate::decode_static_operation(program).ok())
                            .is_some_and(|operation| matches!(operation, StaticOperation::GrantKeyword { keyword: granted, .. }
                                if self.catalog.registries.keywords.id_for(granted.oracle_name()) == Some(*keyword)))
                    })
                }).max_by_key(|ability| ability.ordinal).map(|ability| ability.id);
                positions.entry(after).or_default().push(*keyword);
            }
        }
        blocks.retain(|block| !matches!(block.source, RulesTextBlockSource::IntrinsicKeywords(_)));
        let mut ordered = self.render_keywords(&positions.remove(&None).unwrap_or_default());
        for block in std::mem::take(blocks) {
            let after = match block.source {
                RulesTextBlockSource::Ability(id) => Some(id),
                _ => None,
            };
            ordered.push(block);
            if let Some(id) = after
                && let Some(keywords) = positions.remove(&Some(id))
            {
                ordered.extend(self.render_keywords(&keywords));
            }
        }
        *blocks = ordered;
        true
    }
}
