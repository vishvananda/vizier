//! Counterexamples use the assigned Oracle cards, including their actual faces and costs.
//!
//! Recipient impact: these cards compose existing counter, flying, scry, Saga,
//! transform, sacrifice, infect, proliferate and Clue shapes. The only shared
//! repair is the compliance driver's committed-choice handoff after proliferate.
//! Foundation `foundation.effects.proliferate_into_targeted_saga_chapter` covers
//! both pending continuations and cleanup; the tests below cover legal choices
//! and refused authority/targets. Recipient support remains unverified on this
//! lane: this packet's native replay/checkpoint proof is not `PlayerView` admission.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const GHOST: &str = source!("EVE/bloodied-ghost");
const GRIFFIN: &str = source!("RNA/senate-griffin");
const KIDS: &str = source!("TLA/glider-kids");
const SAGA: &str = source!("NEO/befriending-the-moths-imperial-moth");
const IMP: &str = source!("MBS/flesh-eater-imp");
const DRAKE: &str = source!("NPH/viral-drake");
const CRACKER: &str = source!("MKM/cold-case-cracker");
const HEIR: &str = source!("SOI/heir-of-falkenrath-heir-to-the-night");

struct Outcome {
    executed: ExecutedFixture,
    facts: String,
}

fn session(names: &[&str]) -> impl FnMut(&str, CaseCategory) -> Outcome {
    let mut names = names.to_vec();
    names.extend([
        "Grizzly Bears",
        "Lightning Bolt",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ]);
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "flying-composition-packet.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut fixture = build_fixture(&input, pack).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed =
            execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
        assert_eq!(
            executed.report.category, expected,
            "{:?}\n{source}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        let prior = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..prior]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{:?}",
            executed.report
        );
        let facts = if expected == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
            serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
        } else {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            String::new()
        };
        Outcome { executed, facts }
    }
}

fn facts(outcome: &Outcome, expected: &[&str]) {
    for fact in expected {
        assert!(
            outcome.facts.lines().any(|line| line == *fact),
            "missing {fact}: {}",
            outcome.facts
        );
    }
}

fn keyword(outcome: &Outcome, alias: &str, keyword: &str, present: bool) {
    let engine = &outcome.executed.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &outcome.executed.lineages);
    let current = engine.current_characteristics(aliases[alias]).unwrap();
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(keyword)
        .unwrap();
    assert_eq!(
        current.keywords.contains(&id),
        present,
        "{alias}: {keyword}"
    );
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, extra: &str) -> String {
    format!(
        "{}\n{extra}\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

pub(crate) fn printed_flying_and_entry_counters_are_real() {
    let names = [
        "Bloodied Ghost",
        "Senate Griffin",
        "Glider Kids",
        "Flesh-Eater Imp",
        "Viral Drake",
        "Cold Case Cracker",
    ];
    let sources = [GHOST, GRIFFIN, KIDS, IMP, DRAKE, CRACKER];
    let mut run = session(&names);
    facts(
        &run(GHOST, CaseCategory::Legal),
        &[
            "$ghost.counter[\"-1/-1\"] = 1;",
            "$ghost.power = 2;",
            "$ghost.toughness = 2;",
        ],
    );
    for (name, source) in names.into_iter().zip(sources) {
        for reach in [false, true] {
            let ability = if reach {
                "abilities { keyword reach; }"
            } else {
                ""
            };
            let header = source.split_once("state {").unwrap().0;
            let source = format!(
                "{header}definitions {{ card @blocker {{ name = \"Generic Large Blocker\"; types = [creature]; power = 0; toughness = 8; {ability} }} }}\nstate {{ card \"{name}\" as $flyer {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }} card @blocker as $blocker {{ owner = B; controller = B; zone = battlefield; }} }}\nactions {{ A attack [$flyer] at B hold; B block [$blocker -> $flyer]; }}"
            );
            run(
                &source,
                if reach {
                    CaseCategory::Legal
                } else {
                    CaseCategory::Illegal
                },
            );
        }
    }
}

pub(crate) fn entry_scry_can_keep_the_card_without_drawing() {
    let mut run = session(&["Senate Griffin", "Glider Kids"]);
    for (source, alias) in [(GRIFFIN, "griffin"), (KIDS, "kids")] {
        let keep = source.replace(
            &format!("for ${alias} choice 0 = ordered [$first]"),
            &format!("for ${alias} choice 0 = ordered []"),
        );
        facts(
            &run(&keep, CaseCategory::Legal),
            &[
                "A.library.objects = [$bottom, $first];",
                "A.cards_drawn = 0;",
            ],
        );
        let bad = source
            .split_once(&format!("  A choose for ${alias} choice 0"))
            .unwrap()
            .0;
        run(
            &format!("{bad}  B choose for ${alias} choice 0 = ordered [$first]; }}"),
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn imp_sacrifices_before_resolution_stacks_expires_and_can_sacrifice_itself() {
    let mut run = session(&["Flesh-Eater Imp"]);
    let paid = actions(
        IMP,
        "A activate $imp ability printed 3 creating $activation hold choosing { sacrifice = $food; };",
    );
    facts(
        &run(&paid, CaseCategory::Legal),
        &[
            "$food.zone = A.graveyard;",
            "$imp.power = 2;",
            "$imp.toughness = 2;",
        ],
    );
    let ending = IMP.replace(
        "phase = precombat_main; step = none;",
        "phase = ending; step = end;",
    );
    let twice = actions(
        &ending,
        "A activate $imp ability printed 3 choosing { sacrifice = $food; }; A activate $imp ability printed 3 choosing { sacrifice = $second_food; };",
    );
    facts(
        &run(&twice, CaseCategory::Legal),
        &["$imp.power = 4;", "$imp.toughness = 4;"],
    );
    facts(
        &run(
            &append(&twice, "checkpoint; A pass priority; B pass priority;"),
            CaseCategory::Legal,
        ),
        &["$imp.power = 2;", "$imp.toughness = 2;", "turn.number = 3;"],
    );
    facts(
        &run(
            &actions(
                IMP,
                "A activate $imp ability printed 3 choosing { sacrifice = $imp; };",
            ),
            CaseCategory::Legal,
        ),
        &["$imp.zone = A.graveyard;"],
    );
    let opposing = paid.replace(
        "$food { owner = A; controller = A;",
        "$food { owner = B; controller = B;",
    );
    run(&opposing, CaseCategory::Illegal);
}

pub(crate) fn infect_to_creatures_uses_counters_and_proliferate_requires_blue() {
    let mut run = session(&["Flesh-Eater Imp", "Viral Drake"]);
    for (source, name, damage) in [(IMP, "Flesh-Eater Imp", 2), (DRAKE, "Viral Drake", 1)] {
        let header = source.split_once("state {").unwrap().0;
        let source = format!(
            "{header}definitions {{ card @blocker {{ name = \"Generic Reach Blocker\"; types = [creature]; power = 0; toughness = 8; abilities {{ keyword reach; }} }} }}\nstate {{ card \"{name}\" as $infector {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }} card @blocker as $blocker {{ owner = B; controller = B; zone = battlefield; }} }}\nactions {{ A attack [$infector] at B hold; B block [$blocker -> $infector]; }}"
        );
        facts(
            &run(&source, CaseCategory::Legal),
            &[
                &format!("$blocker.counter[\"-1/-1\"] = {damage};"),
                "$blocker.damage = 0;",
                "B.life = 20;",
            ],
        );
    }
    let wrong = DRAKE.replace("blue: 2, colorless: 6", "white: 2, colorless: 6");
    run(
        &actions(&wrong, "A activate $drake ability printed 3 hold;"),
        CaseCategory::Illegal,
    );
    let repeated = DRAKE.replace("choice 0 = []", "choice 0 = [$marked, B]");
    facts(
        &run(&repeated, CaseCategory::Legal),
        &[
            "$marked.counter[\"+1/+1\"] = 3;",
            "$marked.counter[\"charge\"] = 4;",
            "B.counter[\"poison\"] = 5;",
            "$unselected.counter[\"+1/+1\"] = 1;",
        ],
    );
}

pub(crate) fn heir_limit_is_enforced_before_transform_and_instances_are_independent() {
    let mut run = session(&["Heir of Falkenrath // Heir to the Night"]);
    let source = HEIR.replace("state {", "state { card \"Grizzly Bears\" as $second { owner = A; zone = hand; } card \"Heir of Falkenrath // Heir to the Night\" as $other { owner = A; controller = A; zone = battlefield; }");
    let once = actions(
        &source,
        "A activate $heir ability printed 1 creating $activation hold choosing { discard = $discard; };",
    );
    facts(
        &run(&once, CaseCategory::Legal),
        &[
            "$discard.zone = A.graveyard;",
            "$second.zone = A.hand;",
            "$heir.name = \"Heir of Falkenrath\";",
        ],
    );
    run(
        &append(
            &once,
            "A activate $heir ability printed 1 creating $other_activation hold choosing { discard = $second; };",
        ),
        CaseCategory::Illegal,
    );
    let independent = append(
        &once,
        "A activate $other ability printed 1 creating $other_activation hold choosing { discard = $second; }; A pass priority; B pass priority; A pass priority; B pass priority;",
    );
    let outcome = run(&independent, CaseCategory::Legal);
    facts(
        &outcome,
        &[
            "$heir.name = \"Heir to the Night\";",
            "$other.name = \"Heir to the Night\";",
            "$second.zone = A.graveyard;",
            "$heir.power = 3;",
            "$heir.toughness = 2;",
        ],
    );
    keyword(&outcome, "heir", "Flying", true);
    let empty = actions(
        &HEIR.replace("zone = A.hand", "zone = A.graveyard"),
        "A activate $heir ability printed 1 creating $activation hold choosing { discard = $discard; };",
    );
    run(&empty, CaseCategory::Illegal);
}

pub(crate) fn saga_first_two_chapters_target_only_friendly_creatures_and_return_is_fresh() {
    let mut run = session(&["Befriending the Moths // Imperial Moth"]);
    let target = SAGA.replace(
        "  card oracle \"2ee5f5ad-2f16-40d9-831a-2aefece31b36\" as $early { owner = A; zone = hand; }",
        "",
    );
    let chapter_two = target.replace("\"lore\": 2", "\"lore\": 1");
    let second = actions(
        &chapter_two,
        "A pass priority; B pass priority; A choose for $saga choice 0 = $target; A pass priority; B pass priority;",
    );
    let outcome = run(&second, CaseCategory::Legal);
    facts(
        &outcome,
        &[
            "$saga.counter[\"lore\"] = 2;",
            "$target.power = 3;",
            "$target.toughness = 3;",
            "$saga.name = \"Befriending the Moths\";",
        ],
    );
    keyword(&outcome, "target", "Flying", true);
    let first = target
        .replace(
            "phase = beginning; step = draw;",
            "phase = precombat_main; step = none;",
        )
        .replace(
            "zone = battlefield;\n    counters = {\"lore\": 2};",
            "zone = hand;",
        );
    let first = actions(
        &first,
        "A cast $saga; A choose for $saga choice 0 = $target; A pass priority; B pass priority;",
    );
    let outcome = run(&first, CaseCategory::Legal);
    facts(
        &outcome,
        &[
            "$saga.counter[\"lore\"] = 1;",
            "$target.power = 3;",
            "$target.toughness = 3;",
        ],
    );
    keyword(&outcome, "target", "Flying", true);
    for source in [&first, &second] {
        let opposing = source.replace("$target { owner = A; controller = A;", "$target { owner = B; controller = B;")
            .replace("state {", "state { card oracle \"14c8f55d-d177-4c25-a931-ebeb9e6062a0\" as $friendly { owner = A; controller = A; zone = battlefield; }");
        let prefix = opposing.split_once("A choose for $saga").unwrap().0;
        run(
            &format!("{prefix} A choose for $saga choice 0 = $target; }}"),
            CaseCategory::Illegal,
        );
    }
    let composed = run(SAGA, CaseCategory::Legal);
    facts(
        &composed,
        &[
            "$target.power = 4;",
            "$target.toughness = 4;",
            "$early.counter[\"lore\"] = 2;",
        ],
    );
    keyword(&composed, "target", "Flying", true);
    let fresh = SAGA
        .replace(
            "$saga {\n    owner = A; controller = A; zone = battlefield;",
            "$saga {\n    owner = B; controller = A; zone = battlefield; tapped = true;",
        )
        .replace("\"lore\": 2", "\"lore\": 2, \"charge\": 1");
    assert_ne!(fresh, SAGA);
    let outcome = run(&fresh, CaseCategory::Legal);
    facts(
        &outcome,
        &[
            "$saga.name = \"Imperial Moth\";",
            "$saga.owner = B;",
            "$saga.controller = A;",
            "$saga.power = 2;",
            "$saga.toughness = 4;",
            "$saga.tapped = false;",
        ],
    );
    keyword(&outcome, "saga", "Flying", true);
    assert!(!outcome.facts.contains("$saga.counter["));
}

pub(crate) fn death_investigates_only_on_death_and_the_clue_can_be_spent() {
    let mut run = session(&["Cold Case Cracker"]);
    let source = CRACKER.replace("state {", "state { mana A = { colorless: 2 }; card \"Forest\" as $draw { owner = A; zone = library; }");
    let outcome = run(&source, CaseCategory::Legal);
    facts(
        &outcome,
        &[
            "$created_token_1.card_types = [\"Artifact\"];",
            "$created_token_1.subtypes = [\"Clue\"];",
            "$created_token_1.colors = [];",
            "A.cards_drawn = 0;",
        ],
    );
    let bounce = source.replace("state {", "definitions { card @bounce { name = \"Generic Creature Bounce\"; types = [instant]; oracle_text = \"Return target creature to its owner's hand.\"; } } state {");
    let bounced = run(
        &actions(&bounce, "B cast @bounce as $bounce targeting $cracker;"),
        CaseCategory::Legal,
    );
    facts(
        &bounced,
        &[
            "$cracker.zone = A.hand;",
            "battlefield.objects = [];",
            "A.cards_drawn = 0;",
        ],
    );
    let draw = append(
        &source,
        "B pass priority; A activate $created_token_1 ability printed 1;",
    );
    facts(
        &run(&draw, CaseCategory::Legal),
        &[
            "$draw.zone = A.hand;",
            "A.cards_drawn = 1;",
            "battlefield.objects = [];",
        ],
    );
}

pub(crate) fn proliferate_retains_chapter_choices_through_checkpoints_and_expiration() {
    const SOURCE: &str =
        include_str!("testdata/proliferate-into-targeted-saga-chapter-original.mtg");
    let mut run = session(&[]);
    let outcome = run(SOURCE, CaseCategory::Legal);
    facts(
        &outcome,
        &[
            "$saga.counter[\"lore\"] = 2;",
            "$target.power = 2;",
            "$target.toughness = 3;",
            "turn.number = 3;",
        ],
    );
    keyword(&outcome, "target", "Flying", false);
    let boosted = SOURCE
        .rsplit_once("  A pass priority;\n  B pass priority;")
        .unwrap()
        .0
        .to_owned()
        + "}\n";
    let outcome = run(&boosted, CaseCategory::Legal);
    facts(&outcome, &["$target.power = 3;", "$target.toughness = 4;"]);
    keyword(&outcome, "target", "Flying", true);
    let prefix = SOURCE.split_once("  A choose for $saga").unwrap().0;
    run(
        &format!("{prefix} B choose for $saga choice 0 = $target; }}"),
        CaseCategory::Illegal,
    );
}
