//! Recipient impact: composition of existing static ability grants, step/death
//! observations and object-copy proposals. Owners: `compiler_triggers::attached_token`,
//! `triggers_step`, `triggers_evaluation`, `query_context_references` and `copy_tokens`.
//! Native positive proof:
//! `foundation.effects.aura_granted_step_token`,
//! `foundation.effects.aura_granted_step_token_instances`,
//! `foundation.effects.aura_attached_creature_death_token`,
//! `foundation.effects.aura_upkeep_copy_token`. Counterexamples cover removal before a boundary,
//! sequential and simultaneous source departure, reattachment with a pending trigger,
//! different controllers, copied entry abilities and copiable values.
//! The shared query's sequential-departure counterexamples are also checked in
//! `foundation.effects.attached_source_damage` and
//! `foundation.effects.attached_source_damage_reattached`, natively and through recipients.
//! Integration regressions below verify repeated step grants and optional
//! defending-player draws through serialized views and independent roots.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const GRANT: &str = include_str!("testdata/aura-granted-step-token-original.mtg");
const GRANT_INSTANCES: &str =
    include_str!("testdata/aura-granted-step-token-instances-original.mtg");
const DEATH: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/aura-attached-creature-death-token.mtg"
);
const COPY: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/aura-upkeep-copy-token.mtg");
// Mutations below exercise a free Aura and hypothetical local host abilities.
const COPY_MUTATION: &str = include_str!("testdata/aura-upkeep-copy-token-mutation.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(&[]).unwrap());
    let parsed = parse_input(source, "aura-token.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    assert!(result.report.replay_checked);
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn fact(output: &str, expected: &str) {
    assert!(
        output.lines().any(|line| line == expected),
        "missing {expected}: {output}"
    );
}

#[test]
fn repeated_step_grants_agree_through_recipient_roots() {
    let root_case =
        GRANT_INSTANCES.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
    let sources = [root_case.as_bytes()];
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    let native = execute(
        root_case.as_bytes(),
        "step-grant-instances",
        crate::ExecutionPath::Native,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = execute(
        root_case.as_bytes(),
        "step-grant-instances",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(
        native.output, recipient.output,
        "step-grant instance recipient facts"
    );
}

pub(crate) fn opposing_controllers_keep_granted_and_aura_triggers_distinct() {
    let instances = run(GRANT_INSTANCES);
    fact(&instances, "$created_token_4.controller = B;");
    assert!(!instances.contains("$created_token_5"), "{instances}");
    let granted = run(GRANT);
    fact(&granted, "$created_token_1.controller = B;");
    fact(&granted, "$created_token_2.controller = B;");
    let death = run(DEATH);
    fact(&death, "$created_token_1.controller = A;");
    let copy = run(COPY);
    fact(&copy, "$created_token_1.controller = A;");
}

pub(crate) fn removing_the_grant_before_the_step_prevents_both_triggers() {
    let source = GRANT.replace("definitions {", "definitions { card @remove { name = \"Aura removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }");
    let output = run(&actions(
        &source,
        "A cast @aura as $aura targeting $host; A cast @remove targeting $aura; B attack [] at A; A attack [] at B hold;",
    ));
    assert!(!output.contains("$created_token_"), "{output}");
    fact(&output, "$aura.zone = A.graveyard;");
}

pub(crate) fn copy_uses_copiable_values_and_does_not_target() {
    let source = COPY_MUTATION.replace("definitions {", "definitions { card @buff { name = \"Continuous aura\"; types = [enchantment]; subtypes = [aura]; oracle_text = \"Enchant creature\\nEnchanted creature gets +3/+3.\"; } card @shield { name = \"Global shroud\"; types = [enchantment]; oracle_text = \"Creatures have shroud.\"; }");
    let output = run(&actions(
        &source,
        "A cast @aura as $aura targeting $host; A cast @buff targeting $host; A cast @shield; B attack [] at A; A attack [] at B hold;",
    ));
    fact(&output, "$host.power = 6;");
    fact(&output, "$created_token_1.power = 3;");
    fact(&output, "$created_token_1.toughness = 2;");
    fact(&output, "$created_token_1.controller = A;");
}

pub(crate) fn a_granted_trigger_survives_removal_of_its_granting_aura() {
    let source = GRANT.replace("controller = B;", "controller = A;").replace("definitions {", "definitions { card @remove { name = \"Aura removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }");
    let output = run(&actions(
        &source,
        "A cast @aura as $aura targeting $host; A pass priority; B pass priority; A cast @remove targeting $aura;",
    ));
    fact(&output, "$created_token_1.controller = A;");
    fact(&output, "$aura.zone = A.graveyard;");
}

pub(crate) fn pending_copy_uses_resolution_time_attachment_and_last_known_source() {
    let source = COPY_MUTATION.replace("definitions {", r#"definitions { card @remove { name = "Permanent removal"; types = [instant]; oracle_text = "Destroy target permanent."; }"#);
    let prefix = "A cast @aura as $aura targeting $host; B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority;";
    let pending = run(&actions(&source, prefix));
    assert!(!pending.contains("$created_token_"), "{pending}");
    assert!(!pending.contains("stack.objects = [];"), "{pending}");
    let removed_host = run(&actions(
        &source,
        &format!("{prefix} A cast @remove targeting $host;"),
    ));
    assert!(!removed_host.contains("$created_token_"), "{removed_host}");
    let removed_aura = run(&actions(
        &source,
        &format!("{prefix} A cast @remove targeting $aura;"),
    ));
    fact(&removed_aura, "$created_token_1.power = 3;");
    fact(&removed_aura, "$created_token_1.controller = A;");
    let swept = source.replace("definitions {", "definitions { card @sweep { name = \"Simultaneous removal\"; types = [instant]; abilities { spell destroy_all card_types [creature, enchantment]; } }");
    let simultaneous = run(&actions(&swept, &format!("{prefix} A cast @sweep;")));
    fact(&simultaneous, "$created_token_1.power = 3;");
    fact(&simultaneous, "$created_token_1.controller = A;");
    let moved = source.replace(
        "copy of enchanted creature.\";",
        "copy of enchanted creature.\\n{0}: Attach this Aura to target creature other than enchanted creature.\";",
    ).replace("definitions {", r#"definitions { card @new_host { name = "Replacement creature"; types = [creature]; power = 5; toughness = 6; }"#)
    .replace("state {", "state { card @new_host as $new_host { owner = A; controller = A; zone = battlefield; }");
    let output = run(&actions(
        &moved,
        &format!("{prefix} A activate $aura ability printed 3 targeting $new_host;"),
    ));
    fact(&output, "$created_token_1.power = 5;");
    fact(&output, "$created_token_1.toughness = 6;");
}

pub(crate) fn copy_repeats_once_per_controller_upkeep() {
    let source = COPY_MUTATION.replace("state {", "state { card @host as $extra_a { owner = A; zone = library; } card @host as $extra_b { owner = B; zone = library; }");
    let output = run(&actions(
        &source,
        "A cast @aura as $aura targeting $host; B attack [] at A; A attack [] at B; B attack [] at A; A attack [] at B hold;",
    ));
    fact(&output, "$created_token_1.controller = A;");
    fact(&output, "$created_token_2.controller = A;");
    assert!(!output.contains("$created_token_3"), "{output}");
    let entry = COPY_MUTATION.replace(
        "power = 3; toughness = 2;",
        "power = 3; toughness = 2; oracle_text = \"When this creature enters, you gain 2 life.\";",
    );
    fact(&run(&entry), "A.life = 22;");
}

#[test]
fn optional_defender_draw_and_departed_attachments_agree_through_recipients() {
    let cases = [
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attack-defending-player-optional-draw-accept.mtg"
            ),
            0,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attack-defending-player-optional-draw-decline.mtg"
            ),
            0,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attack-defending-player-optional-draw-rejects-attacking-player-choice.mtg"
            ),
            1,
        ),
        (
            include_str!("../../../compliance/cases/sets/EXO/dizzying-gaze.mtg"),
            0,
        ),
    ];
    let sources: Vec<_> = cases.iter().map(|(source, _)| source.as_bytes()).collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, expected) in cases {
        let source = source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
        let native = execute(
            source.as_bytes(),
            "optional-and-departure",
            crate::ExecutionPath::Native,
        );
        let recipient = execute(
            source.as_bytes(),
            "optional-and-departure",
            crate::ExecutionPath::PlayerView,
        );
        assert_eq!(
            native.code,
            expected,
            "{}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            expected,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(native.output, recipient.output);
        // CR 303.4m and 608.2h use the Aura's most recent attachment.
        // A later Aura departure cannot resurrect an already-ended relation.
        if source.contains("set.EXO.dizzying-gaze") {
            let output = String::from_utf8(recipient.output).unwrap();
            fact(&output, "$flyer.damage = 0;");
            fact(&output, "$flyer.counter[\"-1/-1\"] = 2;");
            fact(&output, "A.life = 22;");
        }
    }
}
