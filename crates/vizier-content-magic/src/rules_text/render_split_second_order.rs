use super::{RulesTextBlock, RulesTextBlockSource, RulesTextRenderer, RulesTextSubstitution};
use crate::{AbilityDefId, DefinitionCatalog, KeywordAbilityId};

#[derive(Clone, Copy)]
pub(super) enum Clause {
    Ability(AbilityDefId),
    Keyword(KeywordAbilityId),
}

/// Split second is a typed static ability between intrinsic keyword groups.
/// A gap is a printed clause, which can contain several comma-separated keywords.
pub(super) fn clauses(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    abilities: &[AbilityDefId],
) -> Option<Vec<Clause>> {
    let definitions = abilities
        .iter()
        .map(|id| catalog.ability(*id))
        .collect::<Option<Vec<_>>>()?;
    let split_ability = definitions.iter().position(|ability| {
        catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|entry| entry.external_id == "casting.split_second")
    })?;
    // Live characteristics store keywords as a sorted set. Their printed
    // positions belong to the typed owner, rather than the caller's set order.
    let source_keywords = match definitions[split_ability].owner {
        crate::AbilityOwner::Face(id) => &catalog.face(id)?.keywords,
        crate::AbilityOwner::Token(id) => &catalog.token(id)?.keywords,
    };
    let split_keyword = source_keywords.iter().position(|id| {
        catalog
            .registries
            .keywords
            .get(*id)
            .is_some_and(|entry| entry.external_id == "Split second")
    })?;
    let intrinsic = |ids: &[KeywordAbilityId]| {
        ids.iter()
            .copied()
            .filter(|id| {
                keywords.contains(id)
                    && super::super::render_keyword_order::is_intrinsic_keyword(catalog, *id)
            })
            .map(Clause::Keyword)
            .collect::<Vec<_>>()
    };
    let mut before = intrinsic(&source_keywords[..split_keyword]);
    let mut after = intrinsic(&source_keywords[split_keyword + 1..]);
    after.extend(intrinsic(
        &keywords
            .iter()
            .copied()
            .filter(|id| !source_keywords.contains(id))
            .collect::<Vec<_>>(),
    ));
    if before.is_empty() && after.is_empty() {
        return None;
    }
    let mut ordered = Vec::new();
    let mut next_ordinal = 0;
    for (index, (id, ability)) in abilities.iter().copied().zip(definitions).enumerate() {
        if ability.ordinal < next_ordinal {
            return None;
        }
        if ability.ordinal > next_ordinal {
            ordered.append(if index <= split_ability {
                &mut before
            } else {
                &mut after
            });
        }
        if index == split_ability && !before.is_empty() {
            return None;
        }
        ordered.push(Clause::Ability(id));
        next_ordinal = ability.ordinal.checked_add(1)?;
    }
    ordered.append(&mut after);
    Some(ordered)
}

impl RulesTextRenderer<'_> {
    /// Reorder complete typed blocks without changing ability grouping or budgets.
    pub(super) fn restore_split_second_order(
        &self,
        keywords: &[KeywordAbilityId],
        abilities: &[AbilityDefId],
        blocks: &mut Vec<RulesTextBlock>,
        current: Option<(crate::CardNameId, &[RulesTextSubstitution])>,
    ) {
        let Some(clauses) = clauses(self.catalog, keywords, abilities) else {
            return;
        };
        let relevant = |block: &RulesTextBlock| match &block.source {
            RulesTextBlockSource::Ability(id) => abilities.contains(id),
            RulesTextBlockSource::IntrinsicKeywords(ids) => {
                ids.iter().all(|id| keywords.contains(id))
            }
            _ => false,
        };
        let Some(start) = blocks.iter().position(relevant) else {
            return;
        };
        let Some(end) = blocks.iter().rposition(relevant) else {
            return;
        };
        let range = &blocks[start..=end];
        if !range.iter().all(relevant) {
            return;
        }
        let mut restored = Vec::new();
        let mut used_abilities = 0;
        for clause in clauses {
            match clause {
                Clause::Ability(id) => {
                    let mut matches = range
                        .iter()
                        .filter(|block| block.source == RulesTextBlockSource::Ability(id));
                    let Some(block) = matches.next() else {
                        return;
                    };
                    if matches.next().is_some() {
                        return;
                    }
                    restored.push(block.clone());
                    used_abilities += 1;
                }
                Clause::Keyword(id) => {
                    let mut keyword_blocks = self.render_keywords(std::slice::from_ref(&id));
                    if let Some((name, substitutions)) = current {
                        for block in &mut keyword_blocks {
                            if self
                                .apply_current_words(block, name, substitutions)
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                    restored.extend(keyword_blocks);
                }
            }
        }
        if used_abilities
            != range
                .iter()
                .filter(|block| matches!(block.source, RulesTextBlockSource::Ability(_)))
                .count()
        {
            return;
        }
        blocks.splice(start..=end, restored);
    }
}
