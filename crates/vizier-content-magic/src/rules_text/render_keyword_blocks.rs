use super::super::token::TermCase;
use super::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextRenderer, RulesTextToken,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_keywords(
        &self,
        keywords: &[crate::KeywordAbilityId],
    ) -> Vec<RulesTextBlock> {
        let rendered = keywords
            .iter()
            .copied()
            .filter(|id| self.is_intrinsic_keyword(*id))
            .collect::<Vec<_>>();
        if rendered.is_empty() {
            return Vec::new();
        }
        if self.reminder_policy == ReminderPolicy::Standard {
            return rendered
                .into_iter()
                .map(|keyword| {
                    let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
                    if let Some(reminder) = self.keyword_reminder(keyword).or_else(|| {
                        self.catalog.registries.keywords.get(keyword).filter(|entry| entry.external_id == "Start your engines!")
                            .map(|_| "If you have no speed, it starts at 1. It increases once on each of your turns when an opponent loses life. Max speed is 4.")
                    }) {
                        tokens.push(RulesTextToken::Text(format!(" ({reminder})")));
                    }
                    RulesTextBlock {
                        source: RulesTextBlockSource::IntrinsicKeywords(vec![keyword]),
                        tokens,
                    }
                })
                .collect();
        }
        let mut blocks = Vec::new();
        let mut group = Vec::new();
        for keyword in rendered {
            let is_devoid = self
                .catalog
                .registries
                .keywords
                .get(keyword)
                .is_some_and(|entry| {
                    matches!(
                        entry.external_id.as_str(),
                        "Bargain" | "Devoid" | "Start your engines!"
                    )
                });
            if is_devoid && !group.is_empty() {
                blocks.push(self.keyword_group(&group));
                group.clear();
            }
            group.push(keyword);
            if is_devoid {
                blocks.push(self.keyword_group(&group));
                group.clear();
            }
        }
        if !group.is_empty() {
            blocks.push(self.keyword_group(&group));
        }
        blocks
    }

    fn keyword_group(&self, rendered: &[crate::KeywordAbilityId]) -> RulesTextBlock {
        let mut tokens = Vec::with_capacity(rendered.len().saturating_mul(2));
        for (index, keyword) in rendered.iter().enumerate() {
            if index != 0 {
                tokens.push(RulesTextToken::Text(", ".to_owned()));
            }
            let term_case = if index > 0
                && self
                    .catalog
                    .registries
                    .keywords
                    .get(*keyword)
                    .is_some_and(|entry| {
                        entry.external_id == "Lifelink"
                            || crate::HexproofFromQuality::ALL
                                .iter()
                                .any(|quality| entry.external_id == quality.oracle_name())
                    }) {
                TermCase::Lowercase
            } else {
                TermCase::Canonical
            };
            tokens.push(RulesTextToken::Keyword(*keyword, term_case));
        }
        RulesTextBlock {
            source: RulesTextBlockSource::IntrinsicKeywords(rendered.to_vec()),
            tokens,
        }
    }
}
