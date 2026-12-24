//! Candidate coverage reports and their semantic gap summaries.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use vizier_content_magic_compiler::{
    CARDPACK_ARTIFACT_VERSION, CardSource, CoverageReport, EVIDENCE_VERSION, UnsupportedReason,
};

use super::{admission, format_hash};

#[cfg(test)]
#[path = "unpayable_cost_tests.rs"]
mod unpayable_cost_tests;

#[derive(Serialize)]
pub(super) struct MachineAudit {
    schema_version: u32,
    compiler_hash: String,
    format_versions: FormatVersions,
    card_count: usize,
    status_counts: BTreeMap<String, usize>,
    cards: Vec<AuditedCard>,
    ranked_gaps: Vec<RankedGap>,
    semantic_clusters: Vec<SemanticCluster>,
}

#[derive(Serialize)]
struct FormatVersions {
    audit_report: u32,
    cardpack_artifact: u16,
    evidence_manifest: u32,
}

#[derive(Serialize)]
struct AuditedCard {
    name: String,
    oracle_id: String,
    status: String,
    provisional_route: String,
    blockers: Vec<CardBlocker>,
    /// The cards that a pack must hold beside this card.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    named_cards: Vec<BlockedCard>,
}

#[derive(Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct CardBlocker {
    gap_kind: String,
    ability_clause: String,
    semantic_fragments: Vec<String>,
    likely_primitives: Vec<String>,
    provisional_route: String,
}

#[derive(Serialize)]
struct RankedGap {
    rank: usize,
    gap_kind: String,
    normalized_template: String,
    semantic_fragments: Vec<String>,
    likely_primitives: Vec<String>,
    provisional_route: String,
    blocked_count: usize,
    complete_unlock_count: usize,
    prerequisite_reuse: u32,
    new_primitives: u32,
    exceptional_interactions: u32,
    score: i64,
    blocked_cards: Vec<BlockedCard>,
    unlocked_cards: Vec<BlockedCard>,
}

#[derive(Serialize)]
struct SemanticCluster {
    rank: usize,
    semantic_fragments: Vec<String>,
    ability_clauses: Vec<String>,
    likely_primitives: Vec<String>,
    provisional_route: String,
    blocked_count: usize,
    complete_unlock_count: usize,
    score: i64,
    blocked_cards: Vec<ClusteredCard>,
    unlocked_cards: Vec<BlockedCard>,
}

#[derive(Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
struct BlockedCard {
    name: String,
    oracle_id: String,
}

#[derive(Serialize)]
struct ClusteredCard {
    name: String,
    oracle_id: String,
    remaining_blocker_count: usize,
}

#[derive(Default)]
struct SemanticClusterAccumulator {
    ability_clauses: BTreeSet<String>,
    likely_primitives: BTreeSet<String>,
    routes: BTreeSet<String>,
    cards: BTreeMap<String, BlockedCard>,
}

pub(super) fn machine_audit_with_hash(
    cards: &[CardSource],
    report: &CoverageReport,
    named: &BTreeMap<String, BTreeSet<(String, String)>>,
    compiler_hash: [u8; 32],
) -> MachineAudit {
    let identities = cards
        .iter()
        .map(|card| (card.oracle_id.as_str(), card))
        .collect::<BTreeMap<_, _>>();
    let mut groups = BTreeMap::<(String, String), Vec<BlockedCard>>::new();
    let mut blockers_by_identity = BTreeMap::<String, Vec<CardBlocker>>::new();
    for coverage in &report.cards {
        let Some(source) = identities.get(coverage.oracle_id.as_str()) else {
            continue;
        };
        for diagnostic in &coverage.diagnostics {
            let kind = diagnostic.reason.code().to_owned();
            let context = diagnostic_context(source, diagnostic.reason, &diagnostic.detail);
            let ability_clause = if diagnostic.reason == UnsupportedReason::UnrenderableRulesText {
                context
            } else {
                normalize_template(&context, &source.name)
            };
            let (semantic_fragments, likely_primitives, provisional_route) =
                clause_semantics(&kind, &ability_clause);
            groups
                .entry((kind.clone(), ability_clause.clone()))
                .or_default()
                .push(BlockedCard {
                    name: source.name.clone(),
                    oracle_id: source.oracle_id.clone(),
                });
            blockers_by_identity
                .entry(source.oracle_id.clone())
                .or_default()
                .push(CardBlocker {
                    gap_kind: kind,
                    ability_clause,
                    semantic_fragments,
                    likely_primitives,
                    provisional_route,
                });
        }
    }
    for blockers in blockers_by_identity.values_mut() {
        blockers.sort();
        blockers.dedup();
    }
    let mut ranked_gaps = groups
        .into_iter()
        .map(|((gap_kind, normalized_template), mut blocked_cards)| {
            blocked_cards.sort_by(|left, right| {
                left.name
                    .cmp(&right.name)
                    .then(left.oracle_id.cmp(&right.oracle_id))
            });
            blocked_cards.dedup_by(|left, right| left.oracle_id == right.oracle_id);
            let blocked_count = blocked_cards.len();
            let (semantic_fragments, likely_primitives, provisional_route) =
                clause_semantics(&gap_kind, &normalized_template);
            let unlocked_cards = blocked_cards
                .iter()
                .filter(|card| {
                    blockers_by_identity
                        .get(&card.oracle_id)
                        .is_some_and(|blockers| blockers.len() == 1)
                })
                .cloned()
                .collect::<Vec<_>>();
            let complete_unlock_count = unlocked_cards.len();
            let prerequisite_reuse = prerequisite_reuse(&gap_kind, &normalized_template);
            let new_primitives = new_primitives(&gap_kind, &normalized_template);
            let exceptional_interactions = u32::from(normalized_template.contains("{card}"));
            let score = i64::try_from(complete_unlock_count).unwrap_or(i64::MAX) * 1_000
                + i64::try_from(blocked_count).unwrap_or(i64::MAX) * 100
                + i64::from(prerequisite_reuse) * 10
                - i64::from(new_primitives) * 15
                - i64::from(exceptional_interactions) * 25;
            RankedGap {
                rank: 0,
                gap_kind,
                normalized_template,
                semantic_fragments,
                likely_primitives,
                provisional_route,
                blocked_count,
                complete_unlock_count,
                prerequisite_reuse,
                new_primitives,
                exceptional_interactions,
                score,
                blocked_cards,
                unlocked_cards,
            }
        })
        .collect::<Vec<_>>();
    ranked_gaps.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then(right.complete_unlock_count.cmp(&left.complete_unlock_count))
            .then(right.blocked_count.cmp(&left.blocked_count))
            .then(left.gap_kind.cmp(&right.gap_kind))
            .then(left.normalized_template.cmp(&right.normalized_template))
    });
    for (index, gap) in ranked_gaps.iter_mut().enumerate() {
        gap.rank = index + 1;
    }
    let semantic_clusters = build_semantic_clusters(&identities, &blockers_by_identity);
    let mut audited_cards = report
        .cards
        .iter()
        .filter_map(|coverage| {
            identities.get(coverage.oracle_id.as_str()).map(|source| {
                let blockers = blockers_by_identity
                    .get(&coverage.oracle_id)
                    .cloned()
                    .unwrap_or_default();
                AuditedCard {
                    name: source.name.clone(),
                    oracle_id: coverage.oracle_id.clone(),
                    status: coverage.status.code().to_owned(),
                    provisional_route: complete_card_route(&blockers),
                    blockers,
                    named_cards: named
                        .get(&coverage.oracle_id)
                        .into_iter()
                        .flatten()
                        .map(|(oracle_id, name)| BlockedCard {
                            name: name.clone(),
                            oracle_id: oracle_id.clone(),
                        })
                        .collect(),
                }
            })
        })
        .collect::<Vec<_>>();
    audited_cards.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then(left.oracle_id.cmp(&right.oracle_id))
    });
    MachineAudit {
        schema_version: 3,
        compiler_hash: format_hash(compiler_hash),
        format_versions: FormatVersions {
            audit_report: 3,
            cardpack_artifact: CARDPACK_ARTIFACT_VERSION,
            evidence_manifest: EVIDENCE_VERSION,
        },
        card_count: report.cards.len(),
        status_counts: report
            .by_status
            .iter()
            .map(|(status, count)| (status.code().to_owned(), *count))
            .collect(),
        cards: audited_cards,
        ranked_gaps,
        semantic_clusters,
    }
}

fn build_semantic_clusters(
    identities: &BTreeMap<&str, &CardSource>,
    blockers_by_identity: &BTreeMap<String, Vec<CardBlocker>>,
) -> Vec<SemanticCluster> {
    let mut groups = BTreeMap::<Vec<String>, SemanticClusterAccumulator>::new();
    for (oracle_id, blockers) in blockers_by_identity {
        let Some(source) = identities.get(oracle_id.as_str()) else {
            continue;
        };
        for blocker in blockers {
            let group = groups
                .entry(cluster_fragments(&blocker.semantic_fragments))
                .or_default();
            group.ability_clauses.insert(blocker.ability_clause.clone());
            group
                .likely_primitives
                .extend(blocker.likely_primitives.iter().cloned());
            group.routes.insert(blocker.provisional_route.clone());
            group.cards.insert(
                oracle_id.clone(),
                BlockedCard {
                    name: source.name.clone(),
                    oracle_id: oracle_id.clone(),
                },
            );
        }
    }
    let mut clusters = groups
        .into_iter()
        .map(|(semantic_fragments, group)| {
            let mut blocked_cards = group
                .cards
                .values()
                .map(|card| {
                    let remaining_blocker_count = blockers_by_identity
                        .get(&card.oracle_id)
                        .map(|blockers| {
                            blockers
                                .iter()
                                .filter(|blocker| {
                                    cluster_fragments(&blocker.semantic_fragments)
                                        != semantic_fragments
                                })
                                .count()
                        })
                        .unwrap_or_default();
                    ClusteredCard {
                        name: card.name.clone(),
                        oracle_id: card.oracle_id.clone(),
                        remaining_blocker_count,
                    }
                })
                .collect::<Vec<_>>();
            blocked_cards.sort_by(|left, right| {
                left.name
                    .cmp(&right.name)
                    .then(left.oracle_id.cmp(&right.oracle_id))
            });
            let unlocked_cards = blocked_cards
                .iter()
                .filter(|card| card.remaining_blocker_count == 0)
                .map(|card| BlockedCard {
                    name: card.name.clone(),
                    oracle_id: card.oracle_id.clone(),
                })
                .collect::<Vec<_>>();
            let complete_unlock_count = unlocked_cards.len();
            let blocked_count = blocked_cards.len();
            let score = i64::try_from(complete_unlock_count).unwrap_or(i64::MAX) * 1_000
                + i64::try_from(blocked_count).unwrap_or(i64::MAX) * 100
                + i64::try_from(group.ability_clauses.len()).unwrap_or(i64::MAX);
            SemanticCluster {
                rank: 0,
                semantic_fragments,
                ability_clauses: group.ability_clauses.into_iter().collect(),
                likely_primitives: group.likely_primitives.into_iter().collect(),
                provisional_route: highest_route(group.routes.iter().map(String::as_str))
                    .to_owned(),
                blocked_count,
                complete_unlock_count,
                score,
                blocked_cards,
                unlocked_cards,
            }
        })
        .collect::<Vec<_>>();
    clusters.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then(right.complete_unlock_count.cmp(&left.complete_unlock_count))
            .then(right.blocked_count.cmp(&left.blocked_count))
            .then(left.semantic_fragments.cmp(&right.semantic_fragments))
    });
    for (index, cluster) in clusters.iter_mut().enumerate() {
        cluster.rank = index + 1;
    }
    clusters
}

fn cluster_fragments(fragments: &[String]) -> Vec<String> {
    let primary = fragments
        .iter()
        .filter(|fragment| {
            [
                "action:",
                "continuous:",
                "cost:",
                "keyword:",
                "replacement:",
                "restriction:",
                "state:",
                "system:",
            ]
            .iter()
            .any(|prefix| fragment.starts_with(prefix))
        })
        .cloned()
        .collect::<BTreeSet<_>>();
    if primary.is_empty() {
        return fragments.to_vec();
    }
    primary
        .into_iter()
        .chain(
            fragments
                .iter()
                .filter(|fragment| {
                    ["ability:", "duration:", "timing:", "trigger:"]
                        .iter()
                        .any(|prefix| fragment.starts_with(prefix))
                })
                .cloned(),
        )
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn diagnostic_context(source: &CardSource, reason: UnsupportedReason, detail: &str) -> String {
    match reason {
        UnsupportedReason::UnsupportedKeyword => detail
            .split('"')
            .nth(1)
            .map_or_else(|| source.keywords.join(" "), str::to_owned),
        UnsupportedReason::UnsupportedLayout => source.layout.clone(),
        UnsupportedReason::UnsupportedSyntax
        | UnsupportedReason::InvalidSource
        | UnsupportedReason::InvalidIr
        | UnsupportedReason::MissingFixture
        | UnsupportedReason::UnrenderableRulesText
        | UnsupportedReason::UnpayableCost => detail.to_owned(),
    }
}

/// Returns a blocker's semantic fragments, likely primitives and route. A
/// rules-text failure clusters by its mechanic alone and needs a renderer
/// change, so its free-text explanation takes no part in classification.
fn clause_semantics(kind: &str, clause: &str) -> (Vec<String>, Vec<String>, String) {
    if kind == UnsupportedReason::UnrenderableRulesText.code() {
        return (
            vec![format!(
                "rules_text:{}",
                admission::rules_text_mechanic(clause)
            )],
            vec!["RulesTextRenderer".to_owned()],
            "B".to_owned(),
        );
    }
    if kind == UnsupportedReason::UnpayableCost.code() {
        return unpayable_cost_semantics(clause);
    }
    let fragments = semantic_fragments(kind, clause);
    let primitives = likely_primitives(clause);
    let route = provisional_route(kind, clause, &fragments, &primitives);
    (fragments, primitives, route)
}

/// Classifies a mana cost the engine cannot pay by the symbol family its
/// clause names first, as in `phyrexian cost {mana}`: every Phyrexian cost is
/// one cluster, needing one payment path.
fn unpayable_cost_semantics(clause: &str) -> (Vec<String>, Vec<String>, String) {
    let family = clause.split_whitespace().next().unwrap_or("unpayable");
    let symbols: &[&str] = match family {
        "phyrexian" => &["ManaSymbol::Phyrexian"],
        _ => &[],
    };
    (
        vec![format!("cost:{family}")],
        ["ManaRequirement"]
            .iter()
            .chain(symbols)
            .map(|primitive| (*primitive).to_owned())
            .collect(),
        "B".to_owned(),
    )
}

fn normalize_template(value: &str, card_name: &str) -> String {
    let replaced = value.replace(card_name, "{card}").to_ascii_lowercase();
    let mut output = String::new();
    let mut characters = replaced.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '{' {
            let mut placeholder = String::new();
            for next in characters.by_ref() {
                if next == '}' {
                    break;
                }
                placeholder.push(next);
            }
            if placeholder == "card" {
                output.push_str("{card}");
            } else {
                output.push_str("{mana}");
            }
        } else if character.is_ascii_digit() {
            while characters.peek().is_some_and(char::is_ascii_digit) {
                characters.next();
            }
            output.push_str("{number}");
        } else if character.is_whitespace() {
            if !output.ends_with(' ') {
                output.push(' ');
            }
        } else {
            output.push(character);
        }
    }
    output.trim().to_owned()
}

fn semantic_fragments(kind: &str, clause: &str) -> Vec<String> {
    let mut fragments = BTreeSet::new();
    if kind == "unsupported_keyword" {
        for keyword in clause.split_whitespace() {
            fragments.insert(format!(
                "keyword:{}",
                keyword.trim_matches(|c: char| !c.is_alphanumeric())
            ));
        }
    }
    let patterns = [
        ("at the beginning", "trigger:step"),
        ("whenever", "trigger:event"),
        ("when ", "trigger:event"),
        ("upkeep", "timing:upkeep"),
        ("untap step", "timing:untap-step"),
        ("end step", "timing:end-step"),
        ("end of combat", "timing:end-of-combat"),
        ("activate only", "restriction:activation-timing"),
        ("additional cost", "cost:additional"),
        ("sacrifice", "action:sacrifice"),
        ("discard", "action:discard"),
        ("damage", "action:damage"),
        ("destroy", "action:destroy"),
        ("draw", "action:draw"),
        ("exile", "action:exile"),
        ("return", "action:return"),
        ("untap", "action:untap"),
        (" tap ", "action:tap"),
        ("mills", "action:mill"),
        ("create", "action:create-token"),
        ("gain control", "continuous:control-change"),
        ("becomes a", "continuous:type-change"),
        ("get +", "continuous:power-toughness"),
        ("gets +", "continuous:power-toughness"),
        ("power is equal", "continuous:power-toughness"),
        ("toughness is equal", "continuous:power-toughness"),
        ("counter on", "state:counters"),
        ("counters on", "state:counters"),
        ("remove a ", "state:remove-counter-or-object"),
        ("prevent", "replacement:prevention"),
        ("can't", "restriction:prohibition"),
        ("doesn't", "restriction:prohibition"),
        ("unless", "condition:unless"),
        (" if ", "condition:if"),
        ("choose", "choice:choose"),
        ("you may", "choice:optional"),
        ("up to", "choice:bounded"),
        ("flip a coin", "random:outcome"),
        ("at random", "random:outcome"),
        ("top x cards of your library", "visibility:hidden-zone"),
        ("top cards of your library", "visibility:hidden-zone"),
        ("for as long as", "duration:conditional"),
        ("until end of turn", "duration:end-of-turn"),
        ("until end of combat", "duration:end-of-combat"),
        ("target", "selection:target"),
        ("each player", "scope:each-player"),
        ("all ", "scope:object-set"),
        ("any number", "scope:variable-set"),
        ("originally printed", "system:set-membership"),
    ];
    for (pattern, fragment) in patterns {
        if clause.contains(pattern) {
            fragments.insert(fragment.to_owned());
        }
    }
    if replacement_shaped(clause) {
        fragments.insert("replacement:replacement".to_owned());
    }
    for (family, _) in proposal_families(clause) {
        fragments.insert(format!("proposal:{family}"));
    }
    if clause.contains(':') {
        fragments.insert("ability:activated".to_owned());
    }
    if fragments.is_empty() {
        fragments.insert(format!("ability:{kind}"));
    }
    fragments.into_iter().collect()
}

fn likely_primitives(clause: &str) -> Vec<String> {
    let patterns = [
        ("target", "TargetSpec"),
        ("at the beginning", "TriggerSpec"),
        ("whenever", "TriggerSpec"),
        ("when ", "TriggerSpec"),
        ("damage", "EffectPrimitive::DealDamage"),
        ("destroy", "ActionKind::DestroyObject"),
        ("sacrifice", "ActionKind::SacrificeObject"),
        ("draw", "EffectPrimitive::Draw"),
        (
            "discard",
            "EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard)",
        ),
        ("tap", "ActionKind::SetObjectTapped"),
        ("counter on", "QueryKind::ObjectCounterCount"),
        ("counters on", "QueryKind::ObjectCounterCount"),
        ("create", "EffectSpec::CreateToken"),
        ("prevent", "ActionKind::CreatePreventionShield"),
        ("until end of turn", "DurationKind::UntilEndOfTurn"),
        ("until end of combat", "DurationKind::UntilEndOfCombat"),
        ("for as long as", "DurationKind::WhileSource"),
        ("get +", "ActionKind::CreateContinuousEffect"),
        ("gets +", "ActionKind::CreateContinuousEffect"),
        ("gain control", "ActionKind::CreateContinuousEffect"),
        ("becomes a", "ActionKind::CreateContinuousEffect"),
        ("choose", "Operation::Choose"),
        ("flip a coin", "ActionKind::RandomBinaryOutcome"),
        ("at random", "ActionKind::RandomBinaryOutcome"),
        ("your library", "RegionKind::Library"),
        ("exile", "RegionKind::Exile"),
        ("return", "Operation::ProposeEvent"),
        ("each player", "SelectorKind::PlayersInTurnOrder"),
    ];
    let mut primitives = patterns
        .into_iter()
        .filter(|(pattern, _)| clause.contains(pattern))
        .map(|(_, primitive)| primitive.to_owned())
        .collect::<BTreeSet<_>>();
    if replacement_shaped(clause) {
        primitives.insert("ActionKind::CreateReplacementEffect".to_owned());
    }
    primitives.extend(
        proposal_families(clause)
            .into_iter()
            .map(|(_, primitive)| primitive.to_owned()),
    );
    primitives.into_iter().collect()
}

fn replacement_shaped(clause: &str) -> bool {
    (clause.contains(" instead") && (clause.contains(" would") || clause.contains("next time")))
        || (clause.starts_with("as this ") && clause.contains(" enters"))
        || clause.contains("choose not to untap")
        || clause.contains("can't untap")
        || clause.contains("doesn't untap")
}

fn proposal_families(clause: &str) -> Vec<(&'static str, &'static str)> {
    let mut families = BTreeSet::new();
    if clause.contains("damage") {
        families.insert(("damage", "ProposalKind::Damage"));
    }
    if clause.contains("life total") || clause.contains("gain life") || clause.contains("lose life")
    {
        families.insert(("life-change", "ProposalKind::LifeChange"));
    }
    if clause.contains("draw") {
        families.insert(("draw", "ProposalKind::Draw"));
    }
    if clause.contains("discard") {
        families.insert(("discard", "ProposalKind::Discard"));
    }
    let entry_tapped =
        clause.contains("enters tapped") || clause.contains("enters the battlefield tapped");
    if !entry_tapped && (clause.contains("tap") || clause.contains("untap")) {
        families.insert(("tap-state", "ProposalKind::TapState"));
    }
    if ["enters", "destroy", "exile", "return", "sacrifice"]
        .iter()
        .any(|pattern| clause.contains(pattern))
    {
        families.insert(("zone-move", "ProposalKind::ZoneMove"));
    }
    if clause.contains("counter on") || clause.contains("counters on") {
        families.insert(("counter-change", "ProposalKind::CounterChange"));
    }
    if clause.contains("create") && clause.contains("token") {
        families.insert(("create-token", "ProposalKind::CreateToken"));
    }
    families.into_iter().collect()
}

fn provisional_route(
    kind: &str,
    clause: &str,
    fragments: &[String],
    primitives: &[String],
) -> String {
    if matches!(
        kind,
        "invalid_source" | "unsupported_layout" | "invalid_ir" | "missing_fixture"
    ) || [
        "originally printed",
        "outside the game",
        "restart the game",
        "owns this card",
        "flip a coin",
        "at random",
        "top x cards of your library",
        "top cards of your library",
    ]
    .iter()
    .any(|pattern| clause.contains(pattern))
        || clause
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| word == "ante")
    {
        return "E".to_owned();
    }
    if [
        "copy of",
        "control of target",
        "control target player",
        "random pile",
        "face down",
        "note the number and kind",
        "blocks all",
    ]
    .iter()
    .any(|pattern| clause.contains(pattern))
    {
        return "D".to_owned();
    }
    if [
        "for as long as",
        "doesn't untap",
        "choose not to untap",
        "until end of",
    ]
    .iter()
    .any(|pattern| clause.contains(pattern))
    {
        return "C".to_owned();
    }
    if fragments
        .iter()
        .any(|fragment| fragment.starts_with("replacement:"))
        && !fragments
            .iter()
            .any(|fragment| fragment.starts_with("proposal:"))
    {
        return "B".to_owned();
    }
    if kind == "unsupported_keyword" || primitives.is_empty() {
        "B".to_owned()
    } else {
        "A".to_owned()
    }
}

fn complete_card_route(blockers: &[CardBlocker]) -> String {
    highest_route(
        blockers
            .iter()
            .map(|blocker| blocker.provisional_route.as_str()),
    )
    .to_owned()
}

fn highest_route<'a>(routes: impl IntoIterator<Item = &'a str>) -> &'static str {
    routes
        .into_iter()
        .max_by_key(|route| match *route {
            "A" => 0,
            "B" => 1,
            "C" => 2,
            "D" => 3,
            "E" => 4,
            _ => 5,
        })
        .map_or("A", |route| match route {
            "A" => "A",
            "B" => "B",
            "C" => "C",
            "D" => "D",
            _ => "E",
        })
}

fn prerequisite_reuse(kind: &str, template: &str) -> u32 {
    if kind == "unsupported_keyword" {
        3
    } else if ["target", "damage", "creature", "mana", "destroy"]
        .iter()
        .filter(|token| template.contains(*token))
        .count()
        >= 2
    {
        2
    } else {
        1
    }
}

fn new_primitives(kind: &str, template: &str) -> u32 {
    match kind {
        "unsupported_syntax" if template.contains(" and ") => 2,
        "unsupported_keyword" | "unsupported_syntax" => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        highest_route, likely_primitives, normalize_template, provisional_route, semantic_fragments,
    };

    #[test]
    fn normalized_audit_templates_preserve_exceptional_card_references() {
        assert_eq!(
            normalize_template("Alpha costs {2}{U}. Alpha 12", "Alpha"),
            "{card} costs {mana}{mana}. {card} {number}"
        );
    }

    #[test]
    fn semantic_audit_exposes_composition_points_and_conservative_routes() {
        let clause = "at the beginning of your upkeep, this creature deals {number} damage to you.";
        assert_eq!(
            semantic_fragments("unsupported_syntax", clause),
            vec![
                "action:damage",
                "proposal:damage",
                "timing:upkeep",
                "trigger:step"
            ]
        );
        let primitives = likely_primitives(clause);
        assert_eq!(
            primitives,
            vec![
                "EffectPrimitive::DealDamage",
                "ProposalKind::Damage",
                "TriggerSpec"
            ]
        );
        let fragments = semantic_fragments("unsupported_syntax", clause);
        assert_eq!(
            provisional_route("unsupported_syntax", clause, &fragments, &primitives),
            "A"
        );
        let enters = "when this enchantment enters, draw a card.";
        assert_eq!(
            provisional_route(
                "unsupported_syntax",
                enters,
                &semantic_fragments("unsupported_syntax", enters),
                &likely_primitives(enters),
            ),
            "A"
        );
        assert_eq!(highest_route(["A", "C", "B"]), "C");
        assert_eq!(
            provisional_route(
                "unsupported_syntax",
                "flip a coin. if you win the flip, draw a card.",
                &semantic_fragments(
                    "unsupported_syntax",
                    "flip a coin. if you win the flip, draw a card.",
                ),
                &["ActionKind::RandomBinaryOutcome".to_owned()],
            ),
            "E"
        );
        assert_eq!(
            provisional_route(
                "unsupported_syntax",
                "look at the top x cards of your library and choose one.",
                &semantic_fragments(
                    "unsupported_syntax",
                    "look at the top x cards of your library and choose one.",
                ),
                &["RegionKind::Library".to_owned()],
            ),
            "E"
        );

        let discard = "draw two cards, then discard three cards.";
        assert!(
            semantic_fragments("unsupported_syntax", discard)
                .contains(&"proposal:discard".to_owned())
        );
        let entry = "as this creature enters, choose a number.";
        let entry_fragments = semantic_fragments("unsupported_syntax", entry);
        assert!(entry_fragments.contains(&"replacement:replacement".to_owned()));
        assert!(entry_fragments.contains(&"proposal:zone-move".to_owned()));
        let enters_tapped = "this artifact enters tapped.";
        let enters_tapped_fragments = semantic_fragments("unsupported_syntax", enters_tapped);
        assert!(enters_tapped_fragments.contains(&"proposal:zone-move".to_owned()));
        assert!(!enters_tapped_fragments.contains(&"proposal:tap-state".to_owned()));
        let conditional_mana = "if you control two lands, add {mana}{mana} instead.";
        assert!(
            !semantic_fragments("unsupported_syntax", conditional_mana)
                .iter()
                .any(|fragment| fragment.starts_with("replacement:"))
        );
        let unknown = "the next time fate would intervene, rewrite it instead.";
        let unknown_fragments = semantic_fragments("unsupported_syntax", unknown);
        assert_eq!(
            provisional_route(
                "unsupported_syntax",
                unknown,
                &unknown_fragments,
                &likely_primitives(unknown),
            ),
            "B"
        );
    }
}
