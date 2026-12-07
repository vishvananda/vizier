use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const DECREE: &str = include_str!("../../../compliance/cases/sets/DTK/great-teacher-s-decree.mtg");
const TERRAMORPH: &str = include_str!("../../../compliance/cases/sets/MH2/terramorph.mtg");
const SWIPE: &str = include_str!("../../../compliance/cases/sets/ROE/virulent-swipe.mtg");
const THALLID: &str = include_str!("../../../compliance/cases/sets/TSP/savage-thallid.mtg");
const ASCETICISM: &str = include_str!("testdata/asceticism-probe.mtg");
const CARAPACE: &str = include_str!("testdata/sets-HML-carapace-mutation.mtg");
const STAMINA: &str = include_str!("testdata/sets-MMQ-stamina-mutation.mtg");
const EMBRACE: &str = include_str!("testdata/sets-USG-gaea-s-embrace-mutation.mtg");
const NAMES: &[&str] = &[
    "Great Teacher's Decree",
    "Terramorph",
    "Virulent Swipe",
    "Savage Thallid",
    "Asceticism",
    "Carapace",
    "Stamina",
    "Gaea's Embrace",
    "Kraken Hatchling",
    "Grizzly Bears",
    "Murder",
    "Forest",
    "Island",
    "Mountain",
    "Swamp",
    "Plains",
];

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn execute(
    source: &str,
) -> (
    proto::ComplianceInput,
    Result<ExecutedFixture, crate::ComplianceError>,
) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(NAMES).unwrap());
    let parsed = parse_input(source, "rebound-regeneration-packet.mtg").unwrap();
    let names = NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &names)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input);
    (input, result)
}

fn run(source: &str, rejected: bool) -> ExecutedFixture {
    let (input, result) = execute(source);
    let result = result.unwrap();
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    assert!(
        result.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| outcome.result() != proto::ActionResult::Rejected),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}",
        result.report
    );
    if rejected {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
        assert_ne!(result.report.diagnostic.as_deref(), Some("sorcery_timing"));
    } else {
        assert!(result.report.replay_checked);
    }
    result
}

fn facts(source: &str) -> String {
    let result = run(source, false);
    let parsed = parse_input(source, "rebound-regeneration-packet.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn keyword(result: &ExecutedFixture, alias: &str, name: &str, present: bool) {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let current = engine.current_characteristics(aliases[alias]).unwrap();
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(name)
        .unwrap();
    assert_eq!(current.keywords.contains(&id), present);
}

pub(crate) fn rebound_effects_expire_and_optional_casts_are_free() {
    let prefix = actions(DECREE, "A cast $decree; A pass priority; B pass priority;");
    let text = facts(&prefix);
    for fact in [
        "$ally.power = 4;",
        "$ally.toughness = 3;",
        "$other_ally.power = 4;",
        "$opponent.power = 2;",
        "$decree.zone = exile;",
    ] {
        assert!(text.contains(fact), "{text}");
    }
    let late = prefix.replace("state {", "definitions {\n card @late { name = \"Generic Late Creature\"; types = [creature]; power = 2; toughness = 2; }\n}\nstate {");
    let late = actions(&late, "A cast $decree; A cast @late as $late;");
    assert!(facts(&late).contains("$late.power = 2;"));
    let end = DECREE
        .split_once("  A choose for $decree")
        .unwrap()
        .0
        .to_owned()
        + "  A choose for $decree choice 0 = [];\n}\n";
    let text = facts(&end);
    assert!(text.contains("$ally.power = 2;"), "{text}");
    assert!(text.contains("$ally.toughness = 2;"), "{text}");
    run(DECREE, false);
    let swipe = run(SWIPE, false);
    keyword(&swipe, "bear", "Deathtouch", false);
    keyword(&swipe, "other", "Deathtouch", true);
    for (source, alias) in [
        (DECREE, "decree"),
        (TERRAMORPH, "terramorph"),
        (SWIPE, "swipe"),
    ] {
        let marker = format!("  A choose for ${alias} choice 0 = ${alias};");
        let decline = source.split_once(&marker).unwrap().0.to_owned()
            + &format!("  A choose for ${alias} choice 0 = [];\n}}\n");
        assert!(facts(&decline).contains(&format!("${alias}.zone = exile;")));
    }
}

fn invalid_search_choice(source: &str) {
    let (_, result) = execute(source);
    let error = result
        .err()
        .expect("a card outside the offered search domain is refused");
    assert_eq!(error.kind(), crate::ComplianceErrorKind::Invalid);
    assert!(
        error
            .to_string()
            .contains("object-group answer is outside the pending choice")
    );
}

pub(crate) fn search_and_thallid_reject_wrong_objects_and_unpaid_costs() {
    let text = facts(TERRAMORPH);
    assert!(text.contains("$forest.tapped = false;"), "{text}");
    assert!(text.contains("$second_forest.tapped = false;"), "{text}");
    invalid_search_choice(&actions(
        TERRAMORPH,
        "A cast $terramorph; A choose for $terramorph choice 0 = [$b_draw];",
    ));
    let nonbasic = TERRAMORPH.replace("state {", "definitions {\n card @nonbasic { name = \"Generic Nonbasic Land\"; types = [land]; }\n}\nstate {\n card @nonbasic as $nonbasic { owner = A; zone = library; }");
    invalid_search_choice(&actions(
        &nonbasic,
        "A cast $terramorph; A choose for $terramorph choice 0 = [$nonbasic];",
    ));
    run(
        &actions(
            TERRAMORPH,
            "A cast $terramorph; A choose for $terramorph choice 0 = [];",
        ),
        false,
    );
    run(THALLID, false);
    let upkeep = "B pass priority; A pass priority; A pass priority; B pass priority;";
    let short = THALLID.replace("\"spore\": 6", "\"spore\": 1");
    run(
        &actions(
            &short,
            &format!("{upkeep} A activate $thallid ability printed 2 creating $token;"),
        ),
        true,
    );
    run(
        &actions(
            THALLID,
            &format!(
                "{upkeep} A activate $thallid ability printed 2 creating $token; A activate $thallid ability printed 3 targeting $token choosing {{ sacrifice = $token; }};"
            ),
        ),
        true,
    );
    run(
        &actions(
            THALLID,
            &format!(
                "{upkeep} A activate $thallid ability printed 2 creating $token; A activate $thallid ability printed 3 targeting $fungus choosing {{ sacrifice = $thallid; }};"
            ),
        ),
        true,
    );
}

pub(crate) fn asceticism_regenerates_and_hexproof_rejects_only_opponents() {
    run(ASCETICISM, true);
    let positive = actions(
        ASCETICISM,
        r#"A activate $asceticism ability printed 2 targeting $bear; A cast "Murder" as $destroy targeting $bear;"#,
    );
    let text = facts(&positive);
    for fact in [
        "$bear.zone = battlefield;",
        "$bear.tapped = true;",
        "$bear.damage = 0;",
    ] {
        assert!(text.contains(fact), "{text}");
    }
    let result = run(&positive, false);
    keyword(&result, "bear", "Hexproof", true);
    let opposing = positive.replace(
        "controller = A; zone = battlefield; damage = 1;",
        "controller = B; zone = battlefield; damage = 1;",
    );
    keyword(&run(&opposing, false), "bear", "Hexproof", false);
    let unpaid = positive.replace(
        "colorless: 2, black: 2, green: 1",
        "colorless: 2, black: 2, green: 0",
    );
    run(
        &actions(
            &unpaid,
            "A activate $asceticism ability printed 2 targeting $bear;",
        ),
        true,
    );
    let second = actions(
        &positive.replace(
            "colorless: 2, black: 2, green: 1",
            "colorless: 3, black: 4, green: 1",
        ),
        r#"A activate $asceticism ability printed 2 targeting $bear; A cast "Murder" as $first targeting $bear; A cast "Murder" as $second targeting $bear;"#,
    );
    assert!(facts(&second).contains("$bear.zone = A.graveyard;"));
}

pub(crate) fn aura_regeneration_preserves_attachment_and_sacrifice_contracts() {
    let carapace = actions(CARAPACE, "A cast $carapace targeting $bear;");
    let text = facts(&carapace);
    assert!(text.contains("$bear.power = 2;"), "{text}");
    assert!(text.contains("$bear.toughness = 4;"), "{text}");
    let result = run(STAMINA, false);
    keyword(&result, "bear", "Vigilance", true);
    keyword(&result, "other", "Vigilance", false);
    let text = facts(STAMINA);
    for fact in [
        "$bear.tapped = false;",
        "$other.tapped = true;",
        "$other.damage = 0;",
    ] {
        assert!(text.contains(fact), "{text}");
    }
    let carapace = actions(
        &CARAPACE.replace(
            "green: 2, colorless: 1, black: 2",
            "green: 2, colorless: 2, black: 4",
        ),
        r#"A cast $carapace targeting $bear; A activate $carapace ability printed 3; A cast "Murder" as $first targeting $bear; A cast "Murder" as $second targeting $bear;"#,
    );
    assert!(facts(&carapace).contains("$bear.zone = A.graveyard;"));
    let embrace = run(EMBRACE, false);
    keyword(&embrace, "bear", "Trample", true);
    let unpaid = EMBRACE.replace(
        "colorless: 3, green: 3, black: 2",
        "colorless: 3, green: 2, black: 2",
    );
    run(
        &actions(
            &unpaid,
            "A cast $embrace targeting $bear; A pass priority; B pass priority; A activate $embrace ability printed 3;",
        ),
        true,
    );
}
