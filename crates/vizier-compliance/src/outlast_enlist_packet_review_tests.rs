//! Existing compositions only: outlast payments/source counters, counter-qualified
//! static grants, enlist's object-group/reflexive trigger, and Aura entry/combat
//! restrictions. Set cases cover resolution; these probes cover near misses and
//! source departure. No recipient mapping changes; recipient support is unverified.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const NIGHTBLADE: &str = include_str!("testdata/mer-ek-nightblade-probe.mtg");
const PRIEST: &str = include_str!("testdata/abzan-battle-priest-probe.mtg");
const CAPTAIN: &str = include_str!("testdata/tuskguard-captain-probe.mtg");
const BOND_KIN: &str = include_str!("../../../compliance/cases/sets/KTK/ainok-bond-kin.mtg");
const SQUAD: &str = include_str!("testdata/longshot-squad-probe.mtg");
const INTERDICTION: &str = include_str!("testdata/pious-interdiction-probe.mtg");
const CAVALIER: &str = include_str!("testdata/argivian-cavalier-probe.mtg");
const CRUSHER: &str = include_str!("testdata/yavimaya-steelcrusher-probe.mtg");

fn compiler(names: &[&str]) -> CasePackCompiler {
    let mut names = names.to_vec();
    names.extend([
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Twiddle",
        "Goblin Piker",
        "Broodhunter Wurm",
    ]);
    CasePackCompiler::for_named_cards(&names).unwrap()
}

fn with_actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool, facts: &[&str]) {
    let parsed = parse_input(source, "outlast-enlist-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if legal {
        assert!(result.report.replay_checked);
    } else {
        let (last, prefix) = result.report.outcomes.split_last().unwrap();
        assert_eq!(last.result(), ActionResult::Rejected);
        assert!(prefix.iter().all(|outcome| matches!(
            outcome.result(),
            ActionResult::Committed | ActionResult::Suspended
        )));
    }
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    for fact in facts {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn counter_grants_require_the_matching_counter_on_each_creature() {
    let compiler = compiler(&[
        "Mer-Ek Nightblade",
        "Abzan Battle Priest",
        "Tuskguard Captain",
        "Ainok Bond-Kin",
        "Longshot Squad",
        "Forest",
    ]);
    for (source, facts) in [
        (
            NIGHTBLADE,
            &[
                "$second.zone = battlefield;",
                "$blocker.zone = B.graveyard;",
            ][..],
        ),
        (PRIEST, &["A.life = 24;", "B.life = 14;"][..]),
        (
            BOND_KIN,
            &["$ally.zone = A.graveyard;", "$second.zone = battlefield;"][..],
        ),
        (CAPTAIN, &["B.life = 18;"][..]),
    ] {
        let source = source.replace("counters = {\"+1/+1\": 1};", "").replace(
            "  A assign combat_damage from $ally = [$second: 1, B: 2];",
            "",
        );
        run(&compiler, &source, true, facts);
    }
    run(
        &compiler,
        &SQUAD.replace("counters = {\"+1/+1\": 1};", ""),
        false,
        &[],
    );
}

pub(crate) fn pious_interdiction_restricts_only_its_host_until_departure() {
    let compiler = compiler(&[
        "Pious Interdiction",
        "Grizzly Bears",
        "Urza's Bauble",
        "Demystify",
    ]);
    let source = INTERDICTION
        .replace("white: 1", "white: 2")
        .replace("  mana A", "  card \"Grizzly Bears\" as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; counters = {\"+0/+1\": 1}; }\n\
          card \"Urza's Bauble\" as $artifact { owner = B; controller = B; zone = battlefield; }\n\
          card \"Forest\" as $draw { owner = B; zone = library; }\n  mana A");
    let cast = "A cast \"Pious Interdiction\" as $aura targeting $target;";
    run(
        &compiler,
        &with_actions(
            &source,
            &format!("{cast} A attack [] at B; B attack [$target] at A hold;"),
        ),
        false,
        &["A.life = 22;"],
    );
    run(
        &compiler,
        &with_actions(
            &source,
            &format!("{cast} A attack [$other] at B hold; B block [$target -> $other];"),
        ),
        false,
        &["A.life = 22;"],
    );
    run(
        &compiler,
        &with_actions(
            &source,
            "A cast \"Pious Interdiction\" as $aura targeting $artifact;",
        ),
        false,
        &["A.life = 20;"],
    );
    run(
        &compiler,
        &with_actions(
            &source,
            &format!(
                "{cast} A cast \"Demystify\" as $remove targeting $aura;\n\
         A attack [$other] at B hold; B block [$target -> $other];"
            ),
        ),
        true,
        &[
            "A.life = 22;",
            "$aura.zone = A.graveyard;",
            "$target.zone = battlefield;",
        ],
    );
}

pub(crate) fn enlist_and_sacrifice_require_eligible_objects_and_payment() {
    let compiler = compiler(&[
        "Argivian Cavalier",
        "Yavimaya Steelcrusher",
        "Blanchwood Treefolk",
        "Urza's Bauble",
    ]);
    let choose = "A cast $helper; A attack [$subject] at B hold; A choose for $subject choice 0 = [$helper];";
    for source in [CAVALIER, CRUSHER] {
        // Only the helper becomes summoning sick; the attacker stays ready.
        let helper = "card \"Blanchwood Treefolk\" as $helper { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }";
        assert!(source.contains(helper), "printed enlist helper anchor");
        let source = source
            .replace(
                helper,
                "card \"Blanchwood Treefolk\" as $helper { owner = A; zone = hand; }",
            )
            .replace(
                "mana A = { colorless: 2, white: 1 };",
                "mana A = { colorless: 4, green: 1 };",
            )
            .replace(
                "mana A = { colorless: 1 };",
                "mana A = { colorless: 4, green: 1 };",
            );
        run(&compiler, &with_actions(&source, choose), false, &[]);
    }
    run(
        &compiler,
        &with_actions(
            CRUSHER,
            "A activate $subject ability printed 2 targeting $artifact;",
        ),
        true,
        &[
            "$subject.zone = A.graveyard;",
            "$artifact.zone = B.graveyard;",
            "$helper.tapped = false;",
        ],
    );
    run(
        &compiler,
        &with_actions(
            &CRUSHER.replace("mana A = { colorless: 1 };", ""),
            "A activate $subject ability printed 2 targeting $artifact;",
        ),
        false,
        &[
            "$subject.zone = battlefield;",
            "$artifact.zone = battlefield;",
        ],
    );
    run(
        &compiler,
        &with_actions(
            CRUSHER,
            "A activate $subject ability printed 2 targeting $helper;",
        ),
        false,
        &["$subject.zone = battlefield;"],
    );
}

// The retained corpus case uses printed paid Outlast abilities. This original
// synthetic case also covers the unprinted zero-mana activation.
#[test]
fn zero_cost_outlast_and_paid_controls_match_both_recipients() {
    let source = include_bytes!("testdata/outlast-zero-cost-activation.mtg");
    let check = include_str!("testdata/outlast-zero-cost-activation.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(source, "outlast-zero-cost", crate::ExecutionPath::Native);
    let recipient = run(
        source,
        "outlast-zero-cost",
        crate::ExecutionPath::PlayerView,
    );
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(recipient.code, 0, "{:?}", recipient.output);
    assert_eq!(output.as_bytes(), recipient.output.as_slice());
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}
