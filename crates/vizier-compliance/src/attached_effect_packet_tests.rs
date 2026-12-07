use crate::*;
use vizier_protocol::vizier::test::compliance::v1 as proto;

#[path = "attached_effect_test_compiler.rs"]
pub(crate) mod compiler;

const LIBRARY: &str = include_str!("testdata/attached-library-review.mtg");
const PHASING: &str = include_str!("testdata/attached-phasing-probe.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}",
        source.split_once("actions {").unwrap().0
    )
}

fn observation(result: &ExecutedFixture, source: &str) -> String {
    let parsed = parse_input(source, "attached-effect.mtg").unwrap();
    let input = elaborate_input(parsed, result.fixture.engine.card_pack()).unwrap();
    serialize_observation(&observe(result, &input).unwrap()).unwrap()
}

fn run_rejected(source: &str) {
    let parsed = parse_input(source, "attached-effect.mtg").unwrap();
    let pack = compiler::get().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Illegal,
        "{:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    assert!(
        result.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| outcome.result() != proto::ActionResult::Rejected)
    );
    assert_eq!(
        result.report.outcomes.last().unwrap().result(),
        proto::ActionResult::Rejected
    );
}

fn run(source: &str) -> ExecutedFixture {
    let parsed = parse_input(source, "attached-effect.mtg").unwrap();
    let pack = compiler::get().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    result
}

const MANA: &str = include_str!("testdata/attached-mana-review.mtg");
const CASCADE: &str = include_str!("testdata/attached-next-spell-review.mtg");

fn attached_mana_grant_operates_on_the_enchanted_land() {
    let prefix = MANA.replace(
        "  A activate $land ability printed 1 producing red;\n  A cast $spell;",
        "",
    );
    let result = run(&prefix);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    assert!(
        engine
            .effective_activated_ability_definition(aliases["land"], 0)
            .unwrap()
            .activation
            .as_ref()
            .unwrap()
            .is_mana_ability
    );
    run(MANA);
}

fn attached_next_spell_grant_gives_mana_to_its_target() {
    let prefix = format!(
        "{}actions {{\n  A cast $inside targeting $artifact;\n}}\n",
        CASCADE.split("actions {").next().unwrap()
    );
    let result = run(&prefix);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    assert!(
        !engine
            .effective_activated_ability_definition(aliases["artifact"], 0)
            .unwrap()
            .activation
            .as_ref()
            .unwrap()
            .is_mana_ability
    );
    let result = run(CASCADE);
    assert!(observation(&result, CASCADE).contains("B.life = 22;"));
}

fn attached_library_handles_short_libraries_and_owner() {
    for (remove, expected) in [
        (vec![], "[$bottom, $moved, $middle, $top]"),
        (vec!["bottom"], "[$moved, $middle, $top]"),
        (vec!["bottom", "middle"], "[$moved, $top]"),
        (vec!["bottom", "middle", "top"], "[$moved]"),
    ] {
        let mut source = LIBRARY.to_owned();
        for alias in remove {
            let line = source
                .lines()
                .find(|line| line.contains(&format!("as ${alias};")))
                .unwrap()
                .to_owned();
            source = source.replace(&line, "");
        }
        let result = run(&source);
        let text = observation(&result, &source);
        assert!(
            text.contains(&format!("B.library.objects = {expected};")),
            "{text}"
        );
        assert!(text.contains("$kept.power = 2;"));
    }
}

fn attached_library_uses_last_known_attachment_and_repeated_activation() {
    let source = crate::with_test_definitions(
        LIBRARY,
        "\n card @remove { name = \"Generic Aura Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }",
    );
    let source = with_actions(
        &source,
        "A cast $weaken targeting $kept;\n A cast $move targeting $moved;\n A activate $move ability printed 3 hold;\n A cast @remove as $remove targeting $move;",
    );
    let result = run(&source);
    assert!(observation(&result, &source).contains("$moved.zone = B.library;"));
    let source = LIBRARY.replace("blue: 4, colorless: 3", "blue: 6, colorless: 6");
    let source = with_actions(
        &source,
        "A cast $weaken targeting $kept; A cast $move targeting $moved; A activate $move ability printed 3 hold; A activate $move ability printed 3;",
    );
    let result = run(&source);
    assert!(
        observation(&result, &source)
            .contains("B.library.objects = [$bottom, $moved, $middle, $top];")
    );
}

fn attached_phasing_repeated_activation_and_controller_untap() {
    let source = PHASING.replace("blue: 3", "blue: 5");
    let source = with_actions(
        &source,
        "A cast $vanishing targeting $creature; A activate $vanishing ability printed 2 hold; A activate $vanishing ability printed 2;",
    );
    let result = run(&source);
    let text = observation(&result, &source);
    assert!(text.contains("$creature.phased_out = true;"), "{text}");
    assert!(text.contains("$vanishing.phased_out = true;"));
    let source = PHASING.replace(
        "state {",
        "state {\n  card \"Mountain\" as $draw { owner = B; zone = library; }",
    );
    let source = with_actions(
        &source,
        "A cast $vanishing targeting $creature; A activate $vanishing ability printed 2; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority; B pass priority; A pass priority;",
    );
    let result = run(&source);
    let text = observation(&result, &source);
    assert!(text.contains("$creature.phased_out = false;"), "{text}");
    assert!(text.contains("$vanishing.phased_out = false;"));
}

fn attached_mana_choices_reject_colorless_and_pay_two_of_each_color() {
    for color in ["white", "blue", "black", "red", "green"] {
        let source = MANA
            .replace("producing red", &format!("producing {color}"))
            .replace("colored red 2", &format!("colored {color} 2"));
        let result = run(&source);
        assert!(observation(&result, &source).contains("A.life = 21;"));
    }
    run_rejected(&with_actions(
        MANA,
        "A cast $aerie targeting $land; A activate $land ability printed 1 producing colorless;",
    ));
    run_rejected(&with_actions(
        MANA,
        "A cast $aerie targeting $land; A activate $land ability printed 1 producing red; A activate $land ability printed 1 producing red;",
    ));
    run_rejected(&with_actions(
        MANA,
        "A activate $land ability printed 1 producing red;",
    ));
}

fn attached_cascade_grant_is_visible_and_only_the_next_spell() {
    let source = with_actions(
        CASCADE,
        "A cast $inside targeting $artifact; A activate $artifact ability printed 1 targeting B; B choose for $artifact choice 0 = 4; A pass priority; B cast $proof hold;",
    );
    let result = run(&source);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let current = engine.current_characteristics(aliases["proof"]).unwrap();
    assert!(
        current
            .abilities
            .iter()
            .filter_map(|id| engine.card_pack().catalog().ability(*id))
            .any(
                |ability| ability.trigger.as_ref().is_some_and(|trigger| trigger.event
                    == vizier_content_magic::TriggerEventKind::SpellCast
                    && trigger.subject == vizier_content_magic::TriggerSubject::Source)
            )
    );
    let source = CASCADE.replace("card @proof_spell as $proof", "card @proof_spell as $second { owner = B; controller = B; zone = hand; }\n card @proof_spell as $proof").replace("state {", "state {\n mana B = { red: 2 };");
    let source = source.replace(
        "  B pass priority;\n}",
        "  B pass priority;\n  A pass priority;\n  B cast $second;\n}",
    );
    let result = run(&source);
    assert!(observation(&result, &source).contains("B.life = 23;"));
}

fn attached_cascade_land_optional_decline_and_expiration() {
    let source = CASCADE
        .replace("types = [artifact]", "types = [land]")
        .replace("choice 0 = $hit", "choice 0 = []");
    let result = run(&source);
    let text = observation(&result, &source);
    assert!(text.contains("$hit.zone = B.library;"), "{text}");
    assert!(text.contains("B.life = 21;"));
    let source = CASCADE.replace("mana_cost = [colored red 2]", "mana_cost = [generic 0]");
    let source = with_actions(
        &source,
        "A cast $inside targeting $artifact; A activate $artifact ability printed 1 targeting B; B choose for $artifact choice 0 = 4; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority; B pass priority; A pass priority; B cast $proof;",
    );
    let result = run(&source);
    assert!(observation(&result, &source).contains("B.life = 21;"));
}

fn attached_cascade_survives_aura_departure_and_other_players_casts() {
    let source = crate::with_test_definitions(
        CASCADE,
        "\n card @remove { name = \"Generic Cascade Aura Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }\n card @noise { name = \"Generic Other Player Spell\"; types = [instant]; oracle_text = \"You gain 1 life.\"; }",
    );
    let source = source.replace("  A pass priority;\n  B cast $proof;", "  A cast @noise as $noise;\n  A cast @remove as $remove targeting $inside;\n  A pass priority;\n  B cast $proof;");
    let result = run(&source);
    let text = observation(&result, &source);
    assert!(text.contains("B.life = 22;"), "{text}");
    assert!(text.contains("A.life = 21;"));
    assert!(text.contains("$inside.zone = A.graveyard;"));
}

fn attached_cascade_target_choice_and_attachment_rejections() {
    let actions = "A cast $inside targeting $artifact; A activate $artifact ability printed 1 targeting B; A choose for $artifact choice 0 = 4;";
    run_rejected(&with_actions(CASCADE, actions));
    run_rejected(&with_actions(
        CASCADE,
        &actions
            .replace("A choose", "B choose")
            .replace("= 4", "= 6"),
    ));
    let creature = CASCADE.replace(
        "types = [artifact]",
        "types = [creature]; power = 2; toughness = 2",
    );
    run_rejected(&with_actions(
        &creature,
        "A cast $inside targeting $artifact;",
    ));
    run_rejected(&with_actions(
        CASCADE,
        "A cast $inside targeting $artifact; A activate $artifact ability printed 1 targeting $artifact;",
    ));
}

fn attached_mana_follows_land_controller_and_loses_grant_on_aura_departure() {
    let source = MANA
        .replace(
            "as $land { owner = A; controller = A",
            "as $land { owner = B; controller = B",
        )
        .replace(
            "as $spell { owner = A; controller = A",
            "as $spell { owner = B; controller = B",
        );
    let source = with_actions(
        &source,
        "A cast $aerie targeting $land; A pass priority; B activate $land ability printed 1 producing red; B cast $spell;",
    );
    let result = run(&source);
    assert!(observation(&result, &source).contains("B.life = 21;"));
    let source = crate::with_test_definitions(
        MANA,
        "\n card @remove { name = \"Generic Mana Aura Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }",
    );
    run_rejected(&with_actions(
        &source,
        "A cast $aerie targeting $land; A cast @remove as $remove targeting $aerie; A activate $land ability printed 1 producing red;",
    ));
}

const CASCADE_TWO_GRANTS_PREFIX: &str = "A cast $inside targeting $artifact; A cast $second_inside targeting $second_artifact; A activate $artifact ability printed 1 targeting B; B choose for $artifact choice 0 = 4; A activate $second_artifact ability printed 1 targeting B; B choose for $second_artifact choice 0 = 4; A pass priority;";

fn concurrent_cascade_source() -> String {
    let mut source = CASCADE.replace(
        "red: 1, green: 1, colorless: 3",
        "red: 2, green: 2, colorless: 6",
    );
    source = source.replace("state {", "state {\n card @aura as $second_inside { owner = A; controller = A; zone = hand; }\n card @artifact as $second_artifact { owner = A; controller = A; zone = battlefield; }");
    source
}

fn attached_cascade_instances_stack_and_do_not_follow_a_recast_card() {
    let source = concurrent_cascade_source();
    let prefix = CASCADE_TWO_GRANTS_PREFIX;
    let held = with_actions(&source, &format!("{prefix} B cast $proof hold;"));
    let result = run(&held);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let current = engine.current_characteristics(aliases["proof"]).unwrap();
    let count = current
        .abilities
        .iter()
        .filter_map(|id| engine.card_pack().catalog().ability(*id))
        .filter(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == vizier_content_magic::TriggerEventKind::SpellCast
            })
        })
        .count();
    assert_eq!(
        count, 1,
        "characteristics index the granted definition once"
    );
    assert_eq!(
        engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .pending_triggers
            .len(),
        2,
        "both grants queue their own trigger for the spell"
    );
    let recast = concurrent_cascade_recast_source();
    let result = run(&recast);
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let current = engine.current_characteristics(aliases["proof"]).unwrap();
    assert!(
        !current
            .abilities
            .iter()
            .filter_map(|id| engine.card_pack().catalog().ability(*id))
            .any(|ability| ability.trigger.as_ref().is_some_and(
                |trigger| trigger.event == vizier_content_magic::TriggerEventKind::SpellCast
            )),
        "grants remain bound to the previous stack incarnation"
    );
}

pub(crate) fn concurrent_cascade_recast_source() -> String {
    let mut source = concurrent_cascade_source();
    let prefix = CASCADE_TWO_GRANTS_PREFIX;
    source = source.replace("    card @hit as $hit;", "").replace("definitions {", "definitions {\n card @return { name = \"Generic Spell Recovery\"; types = [instant]; oracle_text = \"Return target card from your graveyard to your hand.\"; }").replace("state {", "state {\n card @return as $return { owner = B; controller = B; zone = hand; }");
    with_actions(
        &source,
        &format!(
            "{prefix} B cast $proof; B choose for $proof choice 0 = ordered [1, 2]; B pass priority; A pass priority; A pass priority; B pass priority; A pass priority; B pass priority; A pass priority; B cast $return targeting $proof; A pass priority; B cast $proof hold;"
        ),
    )
}

pub(crate) fn assert_packet_behavior() {
    attached_mana_grant_operates_on_the_enchanted_land();
    attached_next_spell_grant_gives_mana_to_its_target();
    attached_library_handles_short_libraries_and_owner();
    attached_library_uses_last_known_attachment_and_repeated_activation();
    attached_phasing_repeated_activation_and_controller_untap();
    attached_mana_choices_reject_colorless_and_pay_two_of_each_color();
    attached_cascade_grant_is_visible_and_only_the_next_spell();
    attached_cascade_instances_stack_and_do_not_follow_a_recast_card();
    attached_cascade_land_optional_decline_and_expiration();
    attached_cascade_survives_aura_departure_and_other_players_casts();
    attached_cascade_target_choice_and_attachment_rejections();
    attached_mana_follows_land_controller_and_loses_grant_on_aura_departure();
}
