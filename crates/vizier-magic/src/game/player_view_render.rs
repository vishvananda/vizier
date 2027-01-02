//! Pure presentation over accepted recipes and pinned public content.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    VisibleRulesTextBlock, VisibleRulesTextProvenance, VisibleRulesTextToken,
    VisibleRulesTextTokenKind, VisibleTextRecipe,
};
use vizier_content_magic::{
    AbilityDefId, AbilityOwner, CurrentRulesTextReport, DefinitionCatalog, FaceDefId,
    KeywordAbilityId, ReminderPolicy, RulesTextBlockSource, RulesTextCache, RulesTextRenderer,
    RulesTextTokenKind,
};
use vizier_core::Hash256;

impl VisibleTextRecipe {
    /// Whether the face index can be that of a token, which has no face row:
    /// 0, or 1 for its back face.
    #[must_use]
    pub const fn is_token_face(face: FaceDefId) -> bool {
        face.index() <= 1
    }

    /// The abilities and keywords that the described object prints: those of
    /// its token when a token owns one of its abilities, else of its face.
    fn printed<'a>(
        &self,
        catalog: &'a DefinitionCatalog,
    ) -> Option<(&'a [AbilityDefId], &'a [KeywordAbilityId])> {
        let token =
            self.abilities
                .iter()
                .find_map(|entry| match catalog.ability(entry.ability)?.owner {
                    AbilityOwner::Token(token) => catalog.token(token),
                    AbilityOwner::Face(_) => None,
                });
        match token {
            Some(token) => Some((&token.abilities, &token.keywords)),
            None => catalog
                .face(self.face)
                .map(|face| (&*face.abilities, &*face.keywords)),
        }
    }

    /// Formats the recipe without querying an engine or reconstructing a world.
    /// The caller must validate the recipe against its accepted `PlayerView`.
    /// Failed formatting reports incomplete text, never different legal actions.
    #[must_use]
    pub fn render_with(
        &self,
        catalog: &DefinitionCatalog,
        content: Hash256,
        cache: &mut RulesTextCache,
    ) -> (Vec<VisibleRulesTextBlock>, bool) {
        if catalog.face(self.face).is_none() && !Self::is_token_face(self.face) {
            return (Vec::new(), false);
        }
        let abilities = self
            .abilities
            .iter()
            .map(|entry| entry.ability)
            .collect::<Vec<_>>();
        let keywords = self
            .keywords
            .iter()
            .map(|entry| entry.keyword)
            .collect::<Vec<_>>();
        let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
        let report = cache.render_current(
            content,
            &renderer,
            self.effective_name,
            &abilities,
            &keywords,
            &self.substitutions,
        );
        render_report(catalog, &report, |source| self.provenance(catalog, source))
    }

    fn provenance(
        &self,
        catalog: &DefinitionCatalog,
        source: &RulesTextBlockSource,
    ) -> VisibleRulesTextProvenance {
        use VisibleRulesTextProvenance::{Copied, Granted, Printed};
        match source {
            RulesTextBlockSource::MixedClause {
                keywords,
                abilities,
            } => {
                let copied = abilities.iter().all(|ability| {
                    self.abilities
                        .iter()
                        .any(|entry| entry.ability == *ability && entry.provenance == Copied)
                }) && keywords.iter().all(|keyword| {
                    self.keywords
                        .iter()
                        .any(|entry| entry.keyword == *keyword && entry.provenance == Copied)
                });
                if copied {
                    Copied
                } else if self.printed(catalog).is_some_and(|(own, own_keywords)| {
                    abilities.iter().all(|ability| own.contains(ability))
                        && keywords
                            .iter()
                            .all(|keyword| own_keywords.contains(keyword))
                }) {
                    Printed
                } else {
                    Granted
                }
            }
            RulesTextBlockSource::Ability(ability) => self
                .abilities
                .iter()
                .find(|entry| entry.ability == *ability)
                .map_or(Granted, |entry| entry.provenance),
            RulesTextBlockSource::AbilityGroup(abilities) => {
                if abilities.iter().all(|ability| {
                    self.abilities
                        .iter()
                        .any(|entry| entry.ability == *ability && entry.provenance == Copied)
                }) {
                    Copied
                } else if self
                    .printed(catalog)
                    .is_some_and(|(own, _)| abilities.iter().all(|ability| own.contains(ability)))
                {
                    // A partly copied group can still be wholly printed. Per-
                    // ingredient provenance alone loses this second predicate.
                    Printed
                } else {
                    Granted
                }
            }
            RulesTextBlockSource::IntrinsicKeywords(keywords) => {
                let all = |provenance| {
                    keywords.iter().all(|keyword| {
                        self.keywords.iter().any(|entry| {
                            entry.keyword == *keyword && entry.provenance == provenance
                        })
                    })
                };
                if all(Copied) {
                    Copied
                } else if all(Printed) {
                    Printed
                } else {
                    Granted
                }
            }
            RulesTextBlockSource::ExactSource(_)
            | RulesTextBlockSource::CastingRestriction(_)
            | RulesTextBlockSource::CommanderPermission(_)
            | RulesTextBlockSource::UnlimitedCopies(_)
            | RulesTextBlockSource::SplitDivider(_)
            | RulesTextBlockSource::Kicker(_)
            | RulesTextBlockSource::Gift(_)
            | RulesTextBlockSource::Buyback(_)
            | RulesTextBlockSource::Madness(_)
            | RulesTextBlockSource::Miracle(_)
            | RulesTextBlockSource::Escape(_)
            | RulesTextBlockSource::Disturb(_)
            | RulesTextBlockSource::ConvertedCast(_)
            | RulesTextBlockSource::Flashback(_)
            | RulesTextBlockSource::Harmonize(_)
            | RulesTextBlockSource::Prototype(_)
            | RulesTextBlockSource::Freerunning(_)
            | RulesTextBlockSource::Prowl(_)
            | RulesTextBlockSource::Spectacle(_)
            | RulesTextBlockSource::Mayhem(_)
            | RulesTextBlockSource::Mutate(_)
            | RulesTextBlockSource::GraveyardDiscard(_)
            | RulesTextBlockSource::Splice(_)
            | RulesTextBlockSource::Sneak(_)
            | RulesTextBlockSource::Suspend(_) => Granted,
        }
    }
}

pub(in crate::game) fn render_report(
    catalog: &DefinitionCatalog,
    report: &CurrentRulesTextReport,
    provenance: impl Fn(&RulesTextBlockSource) -> VisibleRulesTextProvenance,
) -> (Vec<VisibleRulesTextBlock>, bool) {
    let blocks = report
        .blocks
        .iter()
        .filter_map(|block| {
            let tokens = block
                .tokens
                .iter()
                .map(|token| {
                    Some(VisibleRulesTextToken {
                        kind: token_kind(token.token_kind()),
                        text: token.plain_text(catalog).ok()?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(VisibleRulesTextBlock {
                tokens,
                provenance: provenance(&block.source),
                ability: match block.source {
                    RulesTextBlockSource::Ability(ability) => Some(ability),
                    RulesTextBlockSource::ExactSource(_)
                    | RulesTextBlockSource::CastingRestriction(_)
                    | RulesTextBlockSource::CommanderPermission(_)
                    | RulesTextBlockSource::UnlimitedCopies(_)
                    | RulesTextBlockSource::IntrinsicKeywords(_)
                    | RulesTextBlockSource::AbilityGroup(_)
                    | RulesTextBlockSource::MixedClause { .. }
                    | RulesTextBlockSource::SplitDivider(_)
                    | RulesTextBlockSource::Kicker(_)
                    | RulesTextBlockSource::Gift(_)
                    | RulesTextBlockSource::Buyback(_)
                    | RulesTextBlockSource::Madness(_)
                    | RulesTextBlockSource::Miracle(_)
                    | RulesTextBlockSource::Escape(_)
                    | RulesTextBlockSource::Disturb(_)
                    | RulesTextBlockSource::ConvertedCast(_)
                    | RulesTextBlockSource::Flashback(_)
                    | RulesTextBlockSource::Harmonize(_)
                    | RulesTextBlockSource::Prototype(_)
                    | RulesTextBlockSource::Freerunning(_)
                    | RulesTextBlockSource::Prowl(_)
                    | RulesTextBlockSource::Spectacle(_)
                    | RulesTextBlockSource::Mayhem(_)
                    | RulesTextBlockSource::Mutate(_)
                    | RulesTextBlockSource::GraveyardDiscard(_)
                    | RulesTextBlockSource::Splice(_)
                    | RulesTextBlockSource::Sneak(_)
                    | RulesTextBlockSource::Suspend(_) => None,
                },
            })
        })
        .collect::<Vec<_>>();
    let complete = report.is_complete() && blocks.len() == report.blocks.len();
    (blocks, complete)
}

const fn token_kind(value: RulesTextTokenKind) -> VisibleRulesTextTokenKind {
    match value {
        RulesTextTokenKind::Text => VisibleRulesTextTokenKind::Text,
        RulesTextTokenKind::ManaSymbol => VisibleRulesTextTokenKind::ManaSymbol,
        RulesTextTokenKind::TapSymbol => VisibleRulesTextTokenKind::TapSymbol,
        RulesTextTokenKind::UntapSymbol => VisibleRulesTextTokenKind::UntapSymbol,
        RulesTextTokenKind::Number => VisibleRulesTextTokenKind::Number,
        RulesTextTokenKind::CardName => VisibleRulesTextTokenKind::CardName,
        RulesTextTokenKind::Keyword => VisibleRulesTextTokenKind::Keyword,
        RulesTextTokenKind::CardType => VisibleRulesTextTokenKind::CardType,
        RulesTextTokenKind::Subtype => VisibleRulesTextTokenKind::Subtype,
        RulesTextTokenKind::Color => VisibleRulesTextTokenKind::Color,
        RulesTextTokenKind::Zone => VisibleRulesTextTokenKind::Zone,
        RulesTextTokenKind::PlayerReference => VisibleRulesTextTokenKind::PlayerReference,
        RulesTextTokenKind::Counter => VisibleRulesTextTokenKind::Counter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CardPack, VisibleAbilityText};

    fn fixture() -> (CardPack, VisibleTextRecipe) {
        let pack = CardPack::from_json_lines(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000b001","name":"Two Source Land","layout":"normal","type_line":"Land — Plains Island","oracle_text":"({T}: Add {W} or {U}.)"}"#,
        ).unwrap();
        let card = &pack.catalog().cards[0];
        let face = pack.catalog().face(card.default_face).unwrap();
        let recipe = VisibleTextRecipe {
            face: card.default_face,
            effective_name: card.name,
            abilities: face
                .abilities
                .iter()
                .map(|ability| VisibleAbilityText {
                    ability: *ability,
                    provenance: VisibleRulesTextProvenance::Printed,
                })
                .collect(),
            keywords: Vec::new(),
            substitutions: Vec::new(),
        };
        (pack, recipe)
    }

    #[test]
    fn grouped_provenance_preserves_both_copy_and_printed_predicates() {
        mixed_clause_provenance_checks_keywords_and_abilities_together();
        let (pack, mut recipe) = fixture();
        assert_eq!(recipe.abilities.len(), 2);
        let mut cache = RulesTextCache::default();
        let (printed, complete) =
            recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
        assert!(complete);
        assert_eq!(printed.len(), 1, "land abilities are rendered as a group");
        assert!(printed[0].ability.is_none());
        assert_eq!(printed[0].provenance, VisibleRulesTextProvenance::Printed);
        recipe.abilities[0].provenance = VisibleRulesTextProvenance::Copied;
        let (mixed, complete) =
            recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
        assert!(complete);
        assert_eq!(
            mixed, printed,
            "partly copied ingredients may still all be printed"
        );
        recipe.abilities[1].provenance = VisibleRulesTextProvenance::Copied;
        let (copied, complete) =
            recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
        assert!(complete);
        assert_eq!(copied[0].tokens, printed[0].tokens);
        assert_eq!(copied[0].provenance, VisibleRulesTextProvenance::Copied);
        assert_eq!(
            cache.len(),
            1,
            "provenance does not poison the semantic renderer cache"
        );
    }

    fn mixed_clause_provenance_checks_keywords_and_abilities_together() {
        use crate::state::ZoneKind;
        use crate::{MagicEngine, PuzzleCard, PuzzleSetup, VisibleKeywordText};
        use vizier_core::{MatchId, PlayerId};
        let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-00000000b002","name":"Generic Reach Protector","layout":"normal","type_line":"Creature — Insect","oracle_text":"Reach, protection from blue","power":"2","toughness":"2","keywords":["Reach","Protection"]}"#).unwrap();
        let card = &pack.catalog().cards[0];
        let face = pack.catalog().face(card.default_face).unwrap();
        let mut recipe = VisibleTextRecipe {
            face: face.id,
            effective_name: card.name,
            substitutions: Vec::new(),
            abilities: face
                .abilities
                .iter()
                .map(|ability| VisibleAbilityText {
                    ability: *ability,
                    provenance: VisibleRulesTextProvenance::Printed,
                })
                .collect(),
            keywords: face
                .keywords
                .iter()
                .map(|keyword| VisibleKeywordText {
                    keyword: *keyword,
                    provenance: VisibleRulesTextProvenance::Printed,
                })
                .collect(),
        };
        let report = RulesTextRenderer::new(pack.catalog(), ReminderPolicy::None).render_current(
            card.name,
            &face.abilities,
            &face.keywords,
            &[],
        );
        assert!(matches!(
            &report.blocks[0].source,
            RulesTextBlockSource::MixedClause { .. }
        ));
        let source = &report.blocks[0].source;
        let mut cache = RulesTextCache::default();
        let (printed, complete) =
            recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
        assert!(complete);
        assert_eq!(printed[0].provenance, VisibleRulesTextProvenance::Printed);
        assert_eq!(printed[0].ability, None);
        for ability in &mut recipe.abilities {
            ability.provenance = VisibleRulesTextProvenance::Copied;
        }
        let (partly_copied, complete) =
            recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
        assert!(complete);
        assert_eq!(partly_copied, printed);
        for keyword in &mut recipe.keywords {
            keyword.provenance = VisibleRulesTextProvenance::Copied;
        }
        let (copied, complete) =
            recipe.render_with(pack.catalog(), pack.canonical_hash(), &mut cache);
        assert!(complete);
        assert_eq!(copied[0].tokens, printed[0].tokens);
        assert_eq!(copied[0].provenance, VisibleRulesTextProvenance::Copied);
        let foreign_ability = RulesTextBlockSource::MixedClause {
            keywords: face.keywords.clone(),
            abilities: vec![vizier_content_magic::AbilityDefId::from_index(u32::MAX)],
        };
        let foreign_keyword = RulesTextBlockSource::MixedClause {
            keywords: vec![vizier_content_magic::KeywordAbilityId::from_index(u32::MAX)],
            abilities: face.abilities.clone(),
        };
        let engine = MagicEngine::new_puzzle(
            MatchId([220; 16]),
            [220; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![PuzzleCard {
                    definition: card.id,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                }],
            },
        )
        .unwrap();
        let state = engine
            .state()
            .active_objects()
            .find_map(|(_, state)| state.representation.card_like().map(|_| state))
            .unwrap();
        assert_eq!(
            crate::game::projection::rules_text_provenance(pack.catalog(), state, source),
            VisibleRulesTextProvenance::Printed
        );
        for source in [&foreign_ability, &foreign_keyword] {
            assert_eq!(
                recipe.provenance(pack.catalog(), source),
                VisibleRulesTextProvenance::Granted
            );
            assert_eq!(
                crate::game::projection::rules_text_provenance(pack.catalog(), state, source),
                VisibleRulesTextProvenance::Granted
            );
        }
    }

    #[test]
    fn absent_presentation_definitions_report_incomplete_without_inventing_text() {
        let (pack, mut recipe) = fixture();
        recipe.face = vizier_content_magic::FaceDefId::from_index(u32::MAX);
        assert_eq!(
            recipe.render_with(
                pack.catalog(),
                pack.canonical_hash(),
                &mut RulesTextCache::default()
            ),
            (Vec::new(), false)
        );
        recipe.face = pack.catalog().cards[0].default_face;
        recipe.abilities[0].ability = vizier_content_magic::AbilityDefId::from_index(u32::MAX);
        let (_, complete) = recipe.render_with(
            pack.catalog(),
            pack.canonical_hash(),
            &mut RulesTextCache::default(),
        );
        assert!(!complete);
    }
}
