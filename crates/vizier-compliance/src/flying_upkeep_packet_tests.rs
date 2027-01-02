//! Review: these cards compose existing flying, colored controller-only taxes,
//! upkeep payment, phasing, hand visibility and sacrifice/pump programs. Owners:
//! `compiler_cost_modifier`, `compiler_triggers`, `game/projection_zones`,
//! `game/query` and the existing payment and continuous-effect evaluators.
//! Positive/negative proof: the eight set cases, the linked upkeep payment
//! and enchanted permanent phasing foundations, and
//! `foundation.turn.phased_out_permanent_rejects_targets` /
//! `foundation.turn.phasing_invalidates_target_at_resolution`.
//! The tests below check the missing card-specific boundaries, including both
//! recipients' hands before and after source departure. Recipient admission is
//! unverified on this lane: native replay/projection is not `PlayerView` proof.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{MagicEngine, ViewerProjection, state::ZoneKind};

const LEECH: &str = include_str!("testdata/sapphire-leech-legacy.mtg");
const DRAKE: &str = include_str!("../../../compliance/cases/sets/STH/spindrift-drake.mtg");
const HARPY: &str = include_str!("../../../compliance/cases/sets/MMQ/molting-harpy.mtg");
const EYE: &str = include_str!("../../../compliance/cases/sets/NEM/wandering-eye.mtg");
const SWARM: &str = include_str!("../../../compliance/cases/sets/M12/devouring-swarm.mtg");
const PHASERS: [(&str, &str, &str); 3] = [
    (
        "Breezekeeper",
        "breezekeeper",
        include_str!("testdata/breezekeeper-probe.mtg"),
    ),
    (
        "Teferi's Drake",
        "drake",
        include_str!("testdata/teferi-s-drake-probe.mtg"),
    ),
    (
        "Tolarian Drake",
        "drake",
        include_str!("testdata/tolarian-drake-probe.mtg"),
    ),
];

fn run(source: &str, actions: &str, category: CaseCategory) -> (ExecutedFixture, String) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Sapphire Leech",
            "Spindrift Drake",
            "Molting Harpy",
            "Wandering Eye",
            "Devouring Swarm",
            "Aggressive Urge",
            "Urza's Bauble",
            "Breezekeeper",
            "Teferi's Drake",
            "Tolarian Drake",
            "Lure",
            "Bane Alley Blackguard",
            "Grizzly Bears",
            "Giant Growth",
            "Reach Through Mists",
            "Go for the Throat",
            "Forest",
            "Mountain",
            "Island",
        ])
        .unwrap()
    });
    let header = source.split_once("actions {").unwrap().0;
    let source = format!("{header}actions {{ {actions} }}");
    let parsed = parse_input(&source, "flying-upkeep-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let output = if executed.report.category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
    } else {
        String::new()
    };
    assert_eq!(
        executed.report.category, category,
        "{:?}\n{output}",
        executed.report
    );
    (executed, output)
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn sapphire_leech_requires_blue_for_its_controller_only_and_stacks() {
    for mana in ["blue: 1, colorless: 2", "blue: 1, red: 1, colorless: 1"] {
        let source = LEECH.replace("blue: 2, colorless: 2", mana);
        run(&source, "A cast $blue;", CaseCategory::Illegal);
    }
    // A multicolored spell is blue even when it also has another color.
    let multicolor = LEECH.replace("colors = [blue]", "colors = [blue, red]");
    run(
        &multicolor,
        "A cast $blue; A cast $red;",
        CaseCategory::Legal,
    );
    let opponent = LEECH
        .replace("as $blue { owner = A;", "as $blue { owner = B;")
        .replace(
            "mana B = { green: 1 }",
            "mana B = { blue: 1, colorless: 1 }",
        );
    run(
        &opponent,
        "A pass priority; B cast $blue;",
        CaseCategory::Legal,
    );
    let double = LEECH.replace("state {", "state { card \"Sapphire Leech\" as $second { owner = A; controller = A; zone = battlefield; }");
    run(&double, "A cast $blue;", CaseCategory::Illegal);
    run(
        &double.replace("blue: 2, colorless: 2", "blue: 3, colorless: 1"),
        "A cast $blue;",
        CaseCategory::Legal,
    );
    let departed = LEECH.replace("zone = battlefield;", "zone = graveyard;");
    run(
        &departed.replace("blue: 2, colorless: 2", "blue: 1, colorless: 1"),
        "A cast $blue;",
        CaseCategory::Legal,
    );
}

pub(crate) fn upkeep_payment_can_be_declined_and_rejects_wrong_player_or_insufficient_mana() {
    // Each pair changes the lands so that B cannot pay: no blue source for the
    // Drake, and only one source for the Harpy.
    for (source, alias, land, wrong_land) in [
        (
            DRAKE,
            "drake",
            "card \"Island\" as $b_island_1",
            "card \"Wastes\" as $b_island_1",
        ),
        (
            HARPY,
            "harpy",
            "card \"Wastes\" as $b_wastes_2 { owner = B; controller = B; zone = battlefield; }",
            "",
        ),
    ] {
        let prefix = source
            .split_once("actions {")
            .unwrap()
            .1
            .split_once("B payment auto;")
            .unwrap()
            .0;
        let (_, output) = run(
            source,
            &format!("{prefix} B payment cancel;"),
            CaseCategory::Legal,
        );
        facts(&output, &[&format!("${alias}.zone = B.graveyard;")]);
        run(
            source,
            &format!("{prefix} A payment auto;"),
            CaseCategory::Illegal,
        );
        assert!(source.contains(land));
        run(
            &source.replace(land, wrong_land),
            &format!("{prefix} B payment auto;"),
            CaseCategory::Illegal,
        );
        // There is no trigger during the opponent's upkeep.
        let own_upkeep = source.replace("state {", "state { turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }")
            ;
        let (_, output) = run(
            &own_upkeep,
            "B pass priority; A pass priority;",
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                &format!("${alias}.zone = battlefield;"),
                "stack.objects = [];",
            ],
        );
    }
}

pub(crate) fn upkeep_payment_is_required_again_on_the_next_controller_upkeep() {
    for (source, alias) in [(DRAKE, "drake"), (HARPY, "harpy")] {
        let prefix = source
            .split_once("actions {")
            .unwrap()
            .1
            .split_once("B payment auto;")
            .unwrap()
            .0;
        let source = source.replace("state {", "state { card \"Forest\" as $draw_a { owner = A; zone = library; } card \"Forest\" as $draw_b2 { owner = B; zone = library; }");
        let actions = format!(
            "{prefix} B payment auto;
            B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority;
            A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;
            B pass priority; A pass priority; B payment cancel;"
        );
        let (_, output) = run(&source, &actions, CaseCategory::Legal);
        facts(&output, &[&format!("${alias}.zone = B.graveyard;")]);
    }
}

pub(crate) fn phasing_returns_each_card_and_aura_before_untap_and_hides_it_while_out() {
    for (_, alias, source) in PHASERS {
        let out = source
            .split_once("actions {")
            .unwrap()
            .1
            .trim()
            .strip_suffix('}')
            .unwrap();
        let (_, output) = run(source, out, CaseCategory::Legal);
        facts(
            &output,
            &[
                &format!("${alias}.phased_out = true;"),
                &format!("${alias}.tapped = true;"),
                "$lure.phased_out = true;",
            ],
        );
        let probe = source.replace("green: 2", "green: 3");
        run(
            &probe,
            &format!(r#"{out} A cast "Giant Growth" as $probe targeting ${alias} hold;"#),
            CaseCategory::Illegal,
        );
        let source = source.replace("state {", "state { card \"Forest\" as $draw_a2 { owner = A; zone = library; } card \"Forest\" as $draw_b2 { owner = B; zone = library; }");
        let actions = format!(
            "{out}
            A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority;
            B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority;"
        );
        let (_, output) = run(&source, &actions, CaseCategory::Legal);
        facts(
            &output,
            &[
                &format!("${alias}.phased_out = false;"),
                &format!("${alias}.tapped = false;"),
                "$lure.phased_out = false;",
            ],
        );
    }
}

fn visible_hand(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> Vec<ObjectId> {
    let mut projection = ViewerProjection::new(viewer, 1);
    let view = engine.project_with(&mut projection);
    view.zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(owner))
        .unwrap()
        .cards
        .iter()
        .map(|card| projection.resolve(card.handle).unwrap())
        .collect()
}

pub(crate) fn wandering_eye_reveals_every_hand_and_new_cards_only_while_a_source_is_present() {
    let source = EYE.replace("mana A = { green: 2, colorless: 1 }", "mana A = { blue: 1, black: 1, colorless: 1 }")
        .replace("state {", "state { card \"Island\" as $a_draw { owner = A; zone = library; } card \"Island\" as $b_draw { owner = B; zone = library; } player C { life = 20; } card \"Island\" as $c_known { owner = C; zone = hand; }");
    // A card that was revealed stays known while it stays in the hand. A
    // card that arrives after the source left is hidden from the others.
    for (actions, own, others) in [
        ("A pass priority;", 1, 1),
        ("A cast \"Reach Through Mists\" as $draw;", 2, 2),
        (
            "A cast \"Go for the Throat\" as $destroy targeting $eye;",
            1,
            1,
        ),
        (
            "A cast \"Go for the Throat\" as $destroy targeting $eye; \
             A cast \"Reach Through Mists\" as $draw;",
            2,
            1,
        ),
    ] {
        let (result, _) = run(&source, actions, CaseCategory::Legal);
        for viewer in ["A", "B", "C"] {
            for owner in ["A", "B", "C"] {
                let hand = visible_hand(
                    &result.fixture.engine,
                    result.fixture.players[viewer],
                    result.fixture.players[owner],
                );
                let expected = match (owner, viewer == owner) {
                    ("A", true) => own,
                    ("A", false) => others,
                    _ => 1,
                };
                assert_eq!(
                    hand.len(),
                    expected,
                    "{actions}: viewer {viewer}, owner {owner}"
                );
            }
        }
    }
    let double = source.replace("state {", "state { card \"Wandering Eye\" as $second { owner = B; controller = B; zone = battlefield; }");
    let (result, _) = run(
        &double,
        "A cast \"Go for the Throat\" as $destroy targeting $eye;",
        CaseCategory::Legal,
    );
    assert_eq!(
        visible_hand(
            &result.fixture.engine,
            result.fixture.players["A"],
            result.fixture.players["B"]
        )
        .len(),
        1
    );
    let absent = source.replace(
        "as $eye {\n    owner = A; controller = A; zone = battlefield;",
        "as $eye {\n    owner = A; controller = A; zone = graveyard;",
    );
    let (result, _) = run(&absent, "A pass priority;", CaseCategory::Legal);
    assert!(
        visible_hand(
            &result.fixture.engine,
            result.fixture.players["A"],
            result.fixture.players["B"]
        )
        .is_empty()
    );
}

pub(crate) fn devouring_swarm_sacrifices_as_cost_stacks_pumps_and_can_sacrifice_itself() {
    let source = SWARM.replace("state {", "state { card \"Grizzly Bears\" as $second_food { owner = A; controller = A; zone = battlefield; } card \"Grizzly Bears\" as $enemy { owner = B; controller = B; zone = battlefield; } card \"Forest\" as $land { owner = A; controller = A; zone = battlefield; }");
    for sacrifice in ["$enemy", "$land"] {
        run(
            &source,
            &format!(
                "A activate $swarm ability printed 2 choosing {{ sacrifice = {sacrifice}; }};"
            ),
            CaseCategory::Illegal,
        );
    }
    let (_, output) = run(
        &source,
        "A activate $swarm ability printed 2 choosing { sacrifice = $swarm; };",
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$swarm.zone = A.graveyard;",
            "$food.zone = battlefield;",
            "stack.objects = [];",
        ],
    );
    let (_, output) = run(
        &source,
        "A activate $swarm ability printed 2 creating $pump hold choosing { sacrifice = $food; };",
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$food.zone = A.graveyard;",
            "$swarm.power = 2;",
            "$swarm.toughness = 1;",
            "$pump.zone = stack;",
        ],
    );
    let (_, output) = run(
        &source,
        "A activate $swarm ability printed 2 hold choosing { sacrifice = $food; };
        A activate $swarm ability printed 2 choosing { sacrifice = $second_food; };",
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$swarm.power = 4;",
            "$swarm.toughness = 3;",
            "$food.zone = A.graveyard;",
            "$second_food.zone = A.graveyard;",
        ],
    );
    run(
        &source,
        "A activate $swarm ability printed 2 hold choosing { sacrifice = $food; };
        A activate $swarm ability printed 2 choosing { sacrifice = $food; };",
        CaseCategory::Illegal,
    );
}

pub(crate) fn phased_out_permanent_target_refusal_foundation() {
    let source = include_str!("testdata/phased-out-permanent-rejects-targets-original.mtg");
    run(
        source,
        "A cast $spell targeting $subject;",
        CaseCategory::Illegal,
    );
    let (_, output) = run(
        &source.replace("phased_out = true", "phased_out = false"),
        "A cast $spell targeting $subject;",
        CaseCategory::Legal,
    );
    facts(&output, &["$subject.power = 3;", "$subject.toughness = 3;"]);
    // Cover the shared predicate dispatch: single types, type unions,
    // unrestricted permanents, and contextual characteristic predicates.
    for oracle in [
        "Destroy target permanent.",
        "Destroy target creature.",
        "Destroy target artifact.",
        "Destroy target enchantment.",
        "Destroy target artifact or enchantment.",
        "Destroy target blue creature.",
    ] {
        let source = source
            .replace(
                "types = [creature];",
                "types = [creature, artifact, enchantment]; colors = [blue];",
            )
            .replace("Target creature gets +1/+1 until end of turn.", oracle);
        run(
            &source,
            "A cast $spell targeting $subject;",
            CaseCategory::Illegal,
        );
        let (_, output) = run(
            &source.replace("phased_out = true", "phased_out = false"),
            "A cast $spell targeting $subject;",
            CaseCategory::Legal,
        );
        facts(&output, &["$subject.zone = A.graveyard;"]);
    }
}

pub(crate) fn phasing_rechecks_targets_at_resolution_foundation() {
    let source = include_str!("testdata/phasing-invalidates-target-at-resolution-probe.mtg");
    let actions = source
        .split_once("actions {")
        .unwrap()
        .1
        .trim()
        .strip_suffix('}')
        .unwrap();
    let (_, output) = run(source, actions, CaseCategory::Legal);
    facts(
        &output,
        &[
            "$subject.phased_out = true;",
            "$subject.power = 2;",
            "$subject.toughness = 2;",
            "$spell.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    );
}
