//! Recipient impact: these eight cards compose existing typed shapes. The only
//! production repair orders printed/current keyword text in vizier-content-magic;
//! it introduces no action, cost, visibility or continuation representation.
//! Canonical set cases run through native and serialized `PlayerView` execution
//! below, including payment, myriad choice, departure, cleanup and resolution.
//! Negative lock/payment probes use the same recipients. Independent roots are
//! audited by the existing `PlayerView` driver. Support on a separately pinned
//! unified integration checkout remains unverified by this local evidence.
//! Positive cases: `set.GPT.skarrgan-skybreaker`, `set.MOR.mothdust-changeling`,
//! `set.SNC.courier-s-briefcase`, `set.MSC.secure-detention`, `set.M3C.polygoyf`,
//! `set.WWK.khalni-garden`, `set.SPM.robotics-mastery`, `set.USG.barrin-master-wizard`.
//! Negative rule evidence includes
//! `foundation.effects.attached_creature_lock_rejects_attack`,
//! `foundation.effects.attached_creature_lock_rejects_block`,
//! `foundation.effects.attached_creature_lock_rejects_activation`,
//! `foundation.effects.attached_creature_lock_rejects_mana_activation` and
//! `foundation.mana.additional_tap_creature_rejects_foreign`.
use crate::ExecutionPath;

type Session = dyn FnMut(&[u8], &str, ExecutionPath) -> crate::AdapterResult;

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}

const CASES: [(&str, &str); 8] = [
    case!("GPT/skarrgan-skybreaker"),
    case!("MOR/mothdust-changeling"),
    case!("SNC/courier-s-briefcase"),
    case!("MSC/secure-detention"),
    case!("M3C/polygoyf"),
    case!("WWK/khalni-garden"),
    case!("SPM/robotics-mastery"),
    case!("USG/barrin-master-wizard"),
];

// The mutation probes need independent control over card types, mana colors,
// and activated abilities. Production corpus fixtures use printed witnesses.
const LOCK_MUTATIONS: (&str, &str) = (
    include_str!("testdata/secure-detention-mutation-baseline.mtg"),
    include_str!("testdata/secure-detention-mutation-baseline.check"),
);
const BRIEFCASE_MUTATIONS: (&str, &str) = (
    include_str!("testdata/courier-s-briefcase-mutation-baseline.mtg"),
    include_str!("testdata/courier-s-briefcase-mutation-baseline.check"),
);

fn verify(execute: &mut Session, source: &str, check: &str) {
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute(source.as_bytes(), "corpus-packet-review", path);
        let output = String::from_utf8_lossy(&result.output).into_owned();
        let code = u8::from(check.starts_with("illegal;"));
        assert_eq!(result.code, code, "{path:?}: {output}\n{source}");
        // The corpus runner compares set-valued facts and escaped strings
        // semantically. Keep scalar assertions here; the complete observation
        // equality below checks both recipients, including every collection.
        for fact in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "illegal;" && !line.contains(" = ["))
        {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: missing {fact}\n{output}"
            );
        }
        if code == 0 {
            observations.push(output);
        }
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1]);
    }
}

pub(super) fn canonical_cards_and_restrictions_agree_through_recipients() {
    let sources = CASES
        .into_iter()
        .chain([LOCK_MUTATIONS, BRIEFCASE_MUTATIONS])
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, check) in CASES {
        verify(&mut execute, source, check);
    }
    lock_counterexamples(&mut execute);
    briefcase_counterexamples(&mut execute);
}

fn lock_counterexamples(execute: &mut Session) {
    let (source, check) = LOCK_MUTATIONS;
    let cast = "  A cast $detention targeting $target;";
    for action in [
        "A pass priority; B activate $target ability printed 1;",
        "A attack [$target] at B;",
        "A attack [$attacker] at B hold; B block [$target -> $attacker];",
    ] {
        let mut probe = source.replace(cast, &format!("{cast}\n  {action}"));
        if action.starts_with("A attack [$target]") {
            probe = probe.replace("owner = B; controller = B;", "owner = B; controller = A;");
        }
        if action.contains("$attacker") {
            probe = probe.replace("state {", "state {\n  card @artifact_creature as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
        }
        verify(execute, &probe, "illegal;");
    }
    let artifact = source.replace("types = [artifact, creature];", "types = [artifact];");
    verify(execute, &artifact, check);
    verify(
        execute,
        &artifact.replace(
            cast,
            &format!("{cast}\n A pass priority; B activate $target ability printed 1;"),
        ),
        "illegal;",
    );
    let mana = artifact.replace("{1}, {T}: Draw a card.", "{T}: Add {G}.");
    verify(
        execute,
        &mana.replace(
            cast,
            &format!("{cast}\n A pass priority; B activate $target ability printed 1;"),
        ),
        "illegal;",
    );
}

fn briefcase_counterexamples(execute: &mut Session) {
    let (source, check) = BRIEFCASE_MUTATIONS;
    for color in ["white", "blue", "black", "red", "green"] {
        let probe = source
            .replace("colored green 1", &format!("colored {color} 1"))
            .replace("producing green", &format!("producing {color}"));
        verify(execute, &probe, check);
    }
    for alias in ["$mana_source", "$draw_source"] {
        let probe = source.replace(
            &format!(
                "as {alias} {{ owner = A; controller = A; zone = battlefield; tapped = false;"
            ),
            &format!("as {alias} {{ owner = A; controller = A; zone = battlefield; tapped = true;"),
        );
        verify(execute, &probe, "illegal;");
    }
    // Isolate the draw cost: other Briefcases could otherwise be sacrificed
    // by the auto-payer to supply a missing color legitimately.
    let draw_only = source
        .split("actions {")
        .next()
        .unwrap()
        .lines()
        .filter(|line| !line.contains("as $entered") && !line.contains("as $mana_source"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("green: 2", "green: 0");
    verify(
        execute,
        &format!("{draw_only}\nactions {{ A activate $draw_source ability printed 3; }}"),
        "illegal;",
    );
}
