//! This packet composes supported control, target-group, Role, mana and search
//! shapes. Shared owners are `compiler_temporary_control_role`,
//! `compiler_target_group_effect`, `temporary_control_render`, `role_token_render`,
//! and the ordinary engine evaluators. The tests exercise native replay and
//! both recipients at issued-action and resolution boundaries. Integration
//! admission remains unverified without a source-bound lane report.
use crate::ExecutionPath;

const FEALTY: &str = include_str!("../../../compliance/cases/sets/WOE/twisted-fealty.mtg");
const EYE: &str = include_str!("../../../compliance/cases/sets/WWK/pilgrim-s-eye.mtg");
const HAWKER: &str = include_str!("../../../compliance/cases/sets/MOM/omen-hawker.mtg");
const MEGALODON: &str = include_str!("../../../compliance/cases/sets/M21/spined-megalodon.mtg");
const DEPARTED: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/temporary-control-role-primary-departed.mtg"
);

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn check_cases(cases: &[(String, &[&str])]) {
    let sources: Vec<_> = cases.iter().map(|(source, _)| source.as_bytes()).collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, expected) in cases {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(source.as_bytes(), "packet-review", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{path:?}: {output}\n{source}");
            for fact in *expected {
                assert!(
                    output.lines().any(|line| line == *fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
        }
    }
}

pub(crate) fn control_role_keeps_the_surviving_target_group() {
    let role_departed = DEPARTED.replace("targeting $borrowed;", "targeting $enchanted;");
    let both_departed = DEPARTED.replace(
        "target_group 2 = [$enchanted]",
        "target_group 2 = [$borrowed]",
    );
    let omitted = actions(
        DEPARTED,
        "A cast \"Twisted Fealty\" as $spell choosing { target_group 1 = [$borrowed]; target_group 2 = []; };",
    );
    check_cases(&[
        (
            DEPARTED.to_owned(),
            &[
                "$borrowed.zone = B.hand;",
                "$enchanted.power = 3;",
                "$enchanted.controller = B;",
                "stack.objects = [];",
            ],
        ),
        (
            role_departed,
            &[
                "$enchanted.zone = B.hand;",
                "$borrowed.controller = A;",
                "$borrowed.tapped = false;",
                "$borrowed.power = 2;",
                "stack.objects = [];",
            ],
        ),
        (
            both_departed,
            &[
                "$borrowed.zone = B.hand;",
                "$enchanted.power = 2;",
                "$spell.zone = A.graveyard;",
                "stack.objects = [];",
            ],
        ),
        (
            omitted,
            &[
                "$borrowed.controller = A;",
                "$borrowed.tapped = false;",
                "$borrowed.power = 2;",
                "$enchanted.power = 2;",
                "stack.objects = [];",
            ],
        ),
    ]);
}

pub(crate) fn fealty_roles_replace_persist_and_trigger_on_host_departure() {
    let source = FEALTY;
    let same_target = actions(
        source,
        r"
      A cast $fealty choosing { target_group 1 = [$control_target]; target_group 2 = [$control_target]; };
      A attack [$control_target] at B;
    ",
    );
    let omitted = actions(
        source,
        r"
      A cast $fealty choosing { target_group 1 = [$control_target]; target_group 2 = []; };
      A attack [$control_target] at B;
    ",
    );
    let expires = FEALTY.replace(
        "  A attack [$control_target] at B;",
        "  A attack [$control_target] at B;\n  A pass priority; B pass priority;\n  A pass priority; B pass priority;\n  B pass priority; A pass priority;",
    );
    let dies_source = FEALTY.replace(
        "mana A = { red: 1, colorless: 2 };",
        "mana A = { red: 1, colorless: 2, blue: 1 };",
    );
    let dies = actions(
        &dies_source,
        r#"
      A cast $fealty choosing { target_group 1 = [$control_target]; target_group 2 = [$role_target]; };
      A cast "Unsummon" as $bounce targeting $role_target;
      A pass priority; B pass priority;
    "#,
    );
    let replacement = FEALTY.replace("red: 1, colorless: 2", "red: 2, colorless: 4");
    let replacement = actions(
        &replacement,
        r#"
      A cast $fealty choosing { target_group 1 = [$control_target]; target_group 2 = [$role_target]; };
      A cast "Twisted Fealty" as $second choosing { target_group 1 = [$control_target]; target_group 2 = [$role_target]; };
      A pass priority; B pass priority;
      A attack [$control_target] at B;
    "#,
    );
    check_cases(&[
        (
            same_target,
            &[
                "$control_target.controller = A;",
                "$control_target.power = 3;",
                "B.life = 17;",
                "stack.objects = [];",
            ],
        ),
        (
            omitted,
            &[
                "$control_target.controller = A;",
                "$role_target.power = 2;",
                "B.life = 18;",
                "stack.objects = [];",
            ],
        ),
        (
            expires,
            &[
                "$control_target.controller = B;",
                "$role_target.power = 3;",
                "B.life = 18;",
                "stack.objects = [];",
            ],
        ),
        (
            dies,
            &[
                "$role_target.zone = A.hand;",
                "B.life = 19;",
                "stack.objects = [];",
            ],
        ),
        (
            replacement,
            &[
                "$role_target.power = 3;",
                "$role_target.toughness = 3;",
                "B.life = 17;",
                "stack.objects = [];",
            ],
        ),
    ]);
}

pub(crate) fn eye_can_decline_search_and_scry_can_keep_the_top_card() {
    let decline = actions(EYE, "A cast $entered; A cancel decision;");
    let keep = MEGALODON.replace("choice 0 = $top;", "choice 0 = ordered [];");
    check_cases(&[
        (
            decline,
            &[
                "$forest.zone = A.library;",
                "A.library.identity_epoch = 0;",
                "$entered.zone = battlefield;",
                "stack.objects = [];",
            ],
        ),
        (
            keep,
            &[
                "A.library.objects = [$bottom, $top];",
                "$megalodon.tapped = true;",
                "stack.objects = [];",
            ],
        ),
    ]);
}

pub(crate) fn hexproof_and_hawker_restrictions_refuse_only_the_forbidden_action() {
    let hexproof = MEGALODON.replace("definitions {", r#"definitions {
      card @removal { name = "Generic Review Removal"; types = [instant]; oracle_text = "Destroy target creature."; }
    "#);
    let hawker = HAWKER.replace("state {", r#"definitions {
      card @spell { name = "Generic Restricted Spell"; types = [instant]; mana_cost = [colorless 1, colored blue 1]; oracle_text = "You gain 1 life."; }
    }
    state {"#);
    let cases = [
        (
            actions(&hexproof, "A pass priority;"),
            "B cast @removal as $removal targeting $megalodon;",
            "no_legal_targets",
        ),
        (
            actions(&hawker, "A activate $hawker ability printed 1;"),
            "A cast @spell as $spell;",
            "cannot_pay",
        ),
    ];
    // Independently prove every setup action succeeds before the final refusal.
    let sources: Vec<_> = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (prefix, refusal, diagnostic) in cases {
        let result = execute(prefix.as_bytes(), "legal-prefix", ExecutionPath::Native);
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let complete = format!(
            "{} {refusal} }}",
            prefix.trim_end().strip_suffix('}').unwrap()
        );
        let result = execute(
            complete.as_bytes(),
            "forbidden-action",
            ExecutionPath::Native,
        );
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 1, "{output}");
        assert_eq!(output, diagnostic);
        assert!(!output.contains("no_priority"), "{output}");
    }
    check_cases(&[(
        actions(
            &hexproof,
            "A cast @removal as $removal targeting $megalodon;",
        ),
        &["$megalodon.zone = A.graveyard;"],
    )]);
}

#[test]
fn omen_hawker_pays_an_exact_colorless_symbol_and_blue() {
    let compiler = crate::CasePackCompiler::for_named_cards(&["Omen Hawker"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/omen-hawker-colorless-symbol-original.mtg"),
        include_str!("testdata/omen-hawker-colorless-symbol-original.check"),
    );
}
