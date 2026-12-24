use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;

use vizier_content_magic::content_parts::load_pack;
#[cfg(all(test, feature = "oracle-grammar"))]
use vizier_content_magic_compiler::load_cardpack;
use vizier_content_magic_compiler::{
    CardSource, DefinitionCatalog, Layout, ReminderPolicy, RulesTextRenderer,
    normalize_oracle_for_card_comparison,
};

#[path = "rules-text-report/split.rs"]
mod split;
use vizier_content_text::round_trip::{
    Comparison, RoundTripReport, TextUnit, compare, compare_exact,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args_os().skip(1);
    let mut first = arguments.next().ok_or("missing cardpack path")?;
    if first == "--game" {
        if !matches!(
            arguments
                .next()
                .as_deref()
                .and_then(std::ffi::OsStr::to_str),
            Some("magic" | "mtg")
        ) {
            return Err("expected game magic or mtg".into());
        }
        first = arguments.next().ok_or("missing cardpack path")?;
    }
    let require_oracle = first == "--require-oracle";
    let (require_complete, artifact) = if first == "--require-complete" || require_oracle {
        (
            !require_oracle,
            arguments.next().ok_or("missing cardpack path")?,
        )
    } else {
        (false, first)
    };
    let source = arguments.next();
    let assigned = arguments
        .map(|value| {
            value
                .into_string()
                .map_err(|_| "Oracle identity is not UTF-8")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !require_oracle && !assigned.is_empty() {
        return Err("usage: rules-text-report [--require-complete] CARDPACK [SOURCE_JSONL]; --require-oracle CARDPACK SOURCE_JSONL ORACLE_ID...".into());
    }
    let pack = load_pack(Path::new(&artifact))?;
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
    let mut sources = source
        .map(fs::read_to_string)
        .transpose()?
        .map(|input| read_sources(&input))
        .transpose()?;
    if !require_oracle && let Some(sources) = &mut sources {
        add_dependency_sources(&pack.catalog, sources)?;
    }
    if require_oracle {
        check_assigned_oracle(
            &pack.catalog,
            sources
                .as_ref()
                .ok_or("assigned Oracle check requires source")?,
            &assigned,
        )?;
        println!("assigned Oracle comparison passed: {}", assigned.len());
        return Ok(());
    }
    let mut counts = BTreeMap::new();
    for ability in &pack.catalog.abilities {
        let mechanic = pack
            .catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .ok_or("ability has no registered mechanic")?;
        *counts
            .entry(mechanic.external_id.as_str())
            .or_insert(0_usize) += 1;
    }
    for (mechanic, count) in counts {
        println!("{count}\t{mechanic}");
    }
    if let Ok(filter) = env::var("RULES_TEXT_DUMP_MECHANIC") {
        dump_mechanic(&pack.catalog, &filter)?;
    }
    if let Some(sources) = sources {
        let mut comparisons = RoundTripReport::default();
        let mut effective_complete = 0_usize;
        let mut templates = 0_usize;
        let mut gaps = Vec::new();
        let mut effective_gaps = Vec::new();
        for card in &pack.catalog.cards {
            let report = renderer.render_card(card.id);
            let Some(source) = sources.get(&card.oracle_id) else {
                // The template of an emblem has no printed card (rule 114.5).
                templates += usize::from(card.layout == Layout::Emblem && report.is_complete());
                continue;
            };
            let actual = report.plain_text(&pack.catalog)?;
            let expected = source.oracle_text.as_deref().unwrap_or("");
            comparisons.record(
                card.id,
                if report.is_complete() {
                    compare_exact(&[text_unit(expected)], &[text_unit(&actual)])
                } else {
                    Comparison::Incomplete
                },
            );
            if !report.is_complete() || actual != expected {
                gaps.push((source.name.as_str(), expected, actual, report.errors));
            }
            let face = pack
                .catalog
                .face(card.default_face)
                .ok_or("card has no default face")?;
            let effective =
                renderer.render_current(face.name, &face.abilities, &card.keywords, &[]);
            effective_complete += usize::from(effective.is_complete());
            if !effective.is_complete() {
                effective_gaps.push((source.name.as_str(), effective.errors));
            }
        }
        let complete = comparisons.complete() + templates;
        let effective_complete = effective_complete + templates;
        let exact = comparisons.exact();
        println!("\nRENDER COVERAGE");
        println!("cards\t{}", pack.catalog.cards.len());
        println!("complete\t{complete}");
        println!("effective_complete\t{effective_complete}");
        println!("exact\t{exact}");
        println!("gaps\t{}", gaps.len());
        println!("effective_gaps\t{}", effective_gaps.len());
        println!("\nGAPS");
        let gap_limit = env::var("RULES_TEXT_GAP_LIMIT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(40);
        for (name, expected, actual, errors) in gaps.iter().take(gap_limit) {
            println!("\n{name}");
            println!("expected\t{}", expected.replace('\n', " | "));
            println!("actual\t{}", actual.replace('\n', " | "));
            for error in errors {
                println!(
                    "unsupported\t{}\t{}",
                    error.mechanic.as_deref().unwrap_or("unknown"),
                    error.kind
                );
            }
        }
        for (name, errors) in effective_gaps.iter().take(gap_limit) {
            println!("\n{name} (effective)");
            for error in errors {
                println!("unsupported\teffective\t{}", error.kind);
            }
        }
        if require_complete
            && (complete != pack.catalog.cards.len()
                || effective_complete != pack.catalog.cards.len())
        {
            return Err(format!(
                "rules-text rendering is incomplete: canonical {complete}/{}, effective {effective_complete}/{}",
                pack.catalog.cards.len(),
                pack.catalog.cards.len(),
            )
            .into());
        }
    }
    Ok(())
}

#[derive(Debug)]
struct OracleTextMismatch {
    oracle_id: String,
    name: String,
    expected: String,
    actual: String,
}

impl std::fmt::Display for OracleTextMismatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "assigned Oracle text differs for {} ({})\nexpected: {}\nactual: {}",
            self.name, self.oracle_id, self.expected, self.actual,
        )
    }
}

impl Error for OracleTextMismatch {}

fn check_assigned_oracle(
    catalog: &DefinitionCatalog,
    sources: &BTreeMap<String, CardSource>,
    assigned: &[String],
) -> Result<(), Box<dyn Error>> {
    if assigned.is_empty() {
        return Err("assigned Oracle check requires at least one identity".into());
    }
    let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
    for oracle_id in assigned {
        let card = catalog
            .cards
            .iter()
            .find(|card| &card.oracle_id == oracle_id)
            .ok_or_else(|| format!("assigned identity is absent from cardpack: {oracle_id}"))?;
        let source = sources.get(oracle_id).ok_or_else(|| {
            format!("assigned identity is absent from pinned source: {oracle_id}")
        })?;
        if matches!(card.layout, Layout::Adventure | Layout::Split) {
            let report = renderer.render_card(card.id);
            if !report.is_complete() {
                return Err(format!("assigned rules text is incomplete: {oracle_id}").into());
            }
            let face = catalog
                .face(card.default_face)
                .ok_or("card has no default face")?;
            if !renderer
                .render_current(face.name, &face.abilities, &card.keywords, &[])
                .is_complete()
            {
                return Err(
                    format!("assigned effective rules text is incomplete: {oracle_id}").into(),
                );
            }
            let actual = report.plain_text(catalog)?;
            let expected = source_oracle_text(source, card.layout)?;
            if !oracle_matches(&expected, &actual, &source.keywords, &source.name)? {
                return Err(OracleTextMismatch {
                    oracle_id: oracle_id.clone(),
                    name: source.name.clone(),
                    expected,
                    actual,
                }
                .into());
            }
        } else {
            let printed_faces = if matches!(
                source.layout.as_str(),
                "flip" | "transform" | "modal_dfc" | "prepare"
            ) {
                if source.card_faces.len() != card.faces.len() {
                    return Err("assigned source face count differs from cardpack".into());
                }
                card.faces
                    .iter()
                    .zip(&source.card_faces)
                    .map(|(id, face)| {
                        (
                            *id,
                            face.name.as_str(),
                            face.oracle_text.as_deref().unwrap_or(""),
                        )
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![(
                    card.default_face,
                    source.name.as_str(),
                    source
                        .oracle_text
                        .as_deref()
                        .ok_or("assigned source has no Oracle text")?,
                )]
            };
            for (face_id, name, expected) in printed_faces {
                let report = renderer.render_face(card.id, face_id);
                if !report.is_complete() {
                    return Err(
                        format!("assigned rules text is incomplete: {oracle_id}: {name}").into(),
                    );
                }
                let face = catalog.face(face_id).ok_or("card has no printed face")?;
                if !renderer
                    .render_current(face.name, &face.abilities, &face.keywords, &[])
                    .is_complete()
                {
                    return Err(format!(
                        "assigned effective rules text is incomplete: {oracle_id}: {name}"
                    )
                    .into());
                }
                let actual = report.plain_text(catalog)?;
                if !oracle_matches(expected, &actual, &source.keywords, name)? {
                    return Err(OracleTextMismatch {
                        oracle_id: oracle_id.clone(),
                        name: name.to_owned(),
                        expected: expected.to_owned(),
                        actual,
                    }
                    .into());
                }
            }
        }
    }
    Ok(())
}

fn source_oracle_text(source: &CardSource, layout: Layout) -> Result<String, &'static str> {
    if let Some(text) = &source.oracle_text {
        return Ok(text.clone());
    }
    if layout == Layout::Split {
        return split::expected_oracle_text(source);
    }
    if layout == Layout::Adventure {
        let faces = source
            .card_faces
            .iter()
            .filter_map(|face| face.oracle_text.as_deref())
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>();
        if !faces.is_empty() {
            return Ok(faces.join("\n"));
        }
    }
    Err("assigned source has no Oracle text")
}

fn dump_mechanic(
    catalog: &vizier_content_magic_compiler::DefinitionCatalog,
    filter: &str,
) -> Result<(), Box<dyn Error>> {
    println!("\nMECHANIC {filter}");
    for ability in &catalog.abilities {
        let mechanic = catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .ok_or("missing mechanic")?;
        if mechanic.external_id != filter {
            continue;
        }
        let name_id = match ability.owner {
            vizier_content_magic_compiler::AbilityOwner::Face(id) => {
                let face = catalog.face(id).ok_or("missing ability face")?;
                catalog.card(face.card).ok_or("missing ability card")?.name
            }
            vizier_content_magic_compiler::AbilityOwner::Token(id) => {
                catalog.token(id).ok_or("missing ability token")?.name
            }
        };
        let name = catalog
            .registries
            .card_names
            .get(name_id)
            .ok_or("missing card name")?;
        println!("\nCARD {}\n{ability:#?}", name.external_id);
        for program_id in ability_programs(ability) {
            let program = catalog.program(program_id).ok_or("missing program")?;
            println!("{}", program.inspect());
        }
    }
    Ok(())
}

fn ability_programs(
    ability: &vizier_content_magic_compiler::AbilityDefinition,
) -> Vec<vizier_content_magic_compiler::ProgramId> {
    let mut result = [
        ability.programs.condition,
        ability.programs.cost,
        ability.programs.resolution,
        ability.programs.replacement,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    result.extend(ability.programs.continuous.iter().copied());
    result.extend(
        ability
            .static_contributions
            .iter()
            .map(|contribution| contribution.program),
    );
    result
}

fn add_dependency_sources(
    catalog: &DefinitionCatalog,
    sources: &mut BTreeMap<String, CardSource>,
) -> Result<(), serde_json::Error> {
    // Implicit diagrams are definitions in the artifact and require their
    // printed source just as explicit inputs do. Keep supplied text authoritative.
    let dependencies = [
        include_str!("../../../../fixtures/cards/dungeons.jsonl"),
        include_str!("../../../../fixtures/cards/undercity.jsonl"),
    ]
    .join("\n");
    for (identity, source) in read_sources(&dependencies)? {
        if catalog
            .id_for_oracle(&identity)
            .is_some_and(|id| catalog.dungeons.contains_key(&id))
        {
            sources.entry(identity).or_insert(source);
        }
    }
    Ok(())
}

fn read_sources(input: &str) -> Result<BTreeMap<String, CardSource>, serde_json::Error> {
    input
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(serde_json::from_str::<CardSource>)
        .map(|result| result.map(|card| (card.oracle_id.clone(), card)))
        .collect()
}

fn text_unit(text: &str) -> TextUnit<()> {
    TextUnit {
        metadata: (),
        text: text.to_owned(),
    }
}
fn oracle_matches(
    expected: &str,
    actual: &str,
    keywords: &[String],
    card_name: &str,
) -> Result<bool, Box<dyn Error>> {
    Ok(
        compare(&[text_unit(expected)], &[text_unit(actual)], |text| {
            normalize_oracle_for_card_comparison(text, keywords, card_name)
        })?
        .matches(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_policy_keeps_reminders_and_keywords_game_owned() {
        assert!(oracle_matches("Draw a card.", "Draw a card. (A reminder.)", &[], "").unwrap());
        assert!(
            oracle_matches(
                "Flying, haste",
                "Flying\nHaste",
                &["Flying".into(), "Haste".into()],
                "",
            )
            .unwrap()
        );
        assert!(!oracle_matches("Draw a card.", "Draw two cards.", &[], "").unwrap());
        assert!(oracle_matches("(unclosed", "(unclosed", &[], "").is_err());
    }

    #[test]
    #[cfg(feature = "oracle-grammar")]
    fn assigned_check_rejects_missing_sources_and_complete_but_wrong_text() {
        let artifact = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/cardpacks/vertical-slice.vzc");
        let pack = load_cardpack(&fs::read(artifact).expect("fixture")).expect("valid pack");
        let card = pack.catalog.cards.first().expect("nonempty baseline pack");
        let ids = vec![card.oracle_id.clone()];
        assert!(check_assigned_oracle(&pack.catalog, &BTreeMap::new(), &ids).is_err());
        assert!(check_assigned_oracle(&pack.catalog, &BTreeMap::new(), &[]).is_err());
        let report =
            RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None).render_card(card.id);
        assert!(
            report.is_complete(),
            "render report errors: {:?}",
            report.errors
        );
        let actual = report.plain_text(&pack.catalog).expect("render");
        let mut source: CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": card.oracle_id, "name": "Evidence source", "layout": "normal",
            "oracle_text": actual,
        }))
        .expect("source");
        let mut sources = BTreeMap::from([(card.oracle_id.clone(), source.clone())]);
        check_assigned_oracle(&pack.catalog, &sources, &ids).expect("correct source");
        source.oracle_text = Some(format!("{actual}\nDraw seven cards."));
        sources.insert(card.oracle_id.clone(), source);
        let error = check_assigned_oracle(&pack.catalog, &sources, &ids).expect_err("wrong source");
        let mismatch = error
            .downcast_ref::<OracleTextMismatch>()
            .expect("typed mismatch");
        assert_eq!(mismatch.oracle_id, card.oracle_id);
        assert_eq!(mismatch.actual, actual);
        assert_eq!(mismatch.expected, format!("{actual}\nDraw seven cards."));
        assert!(check_assigned_oracle(&pack.catalog, &sources, &["missing".to_owned()]).is_err());
        let venture_source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d100","name":"Generic Venture Source","layout":"normal","type_line":"Sorcery","oracle_text":"Venture into the dungeon."}"#;
        let rules = vizier_content_magic_compiler::default_ruleset().unwrap();
        let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
        let venture = grammar.compile_json_line(venture_source, &rules).unwrap();
        let evidence = vizier_content_magic_compiler::draft_evidence(&[venture]).unwrap();
        let artifact = grammar
            .compile_cardpack_artifact(venture_source, &evidence)
            .unwrap();
        let dependency_pack = load_cardpack(&artifact).unwrap();
        let mut dependency_sources = read_sources(venture_source).unwrap();
        add_dependency_sources(&dependency_pack.catalog, &mut dependency_sources).unwrap();
        let identities: Vec<_> = dependency_pack
            .catalog
            .cards
            .iter()
            .map(|card| card.oracle_id.clone())
            .collect();
        assert_eq!(identities.len(), 4);
        check_assigned_oracle(&dependency_pack.catalog, &dependency_sources, &identities).unwrap();
        let diagram = dependency_pack.catalog.dungeons.values().next().unwrap();
        let diagram_identity = &dependency_pack
            .catalog
            .card(diagram.card())
            .unwrap()
            .oracle_id;
        dependency_sources
            .get_mut(diagram_identity)
            .unwrap()
            .oracle_text = Some("Draw seven cards.".into());
        add_dependency_sources(&dependency_pack.catalog, &mut dependency_sources).unwrap();
        assert!(
            check_assigned_oracle(&dependency_pack.catalog, &dependency_sources, &identities)
                .is_err()
        );

        let adventure: CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000715",
            "name": "Generic Guardian // Break the Relic",
            "layout": "adventure",
            "card_faces": [
                {"name": "Generic Guardian", "type_line": "Creature", "power": "2", "toughness": "1"},
                {"name": "Break the Relic", "type_line": "Sorcery — Adventure", "oracle_text": "Destroy target artifact. (Then exile this card. You may cast the creature later from exile.)"}
            ]
        })).unwrap();
        assert_eq!(
            source_oracle_text(&adventure, Layout::Adventure).unwrap(),
            adventure.card_faces[1].oracle_text.as_deref().unwrap()
        );
    }
}
