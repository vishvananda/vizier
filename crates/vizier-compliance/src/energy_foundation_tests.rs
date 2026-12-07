//! Energy gain and energy casting exercise production Oracle lowering and replay.

type Session = Box<dyn FnMut(&[u8], &str, crate::ExecutionPath) -> crate::AdapterResult>;
thread_local! {
    static FIXTURES: std::cell::RefCell<Session> = std::cell::RefCell::new(
        Box::new(crate::adapter::fixture_session_with_path()));
}
fn execute(bytes: &[u8], relative: &str, path: crate::ExecutionPath) -> crate::AdapterResult {
    FIXTURES.with(|session| session.borrow_mut()(bytes, relative, path))
}
fn compare(relative: &str, bytes: &[u8]) {
    let native = execute(bytes, relative, crate::ExecutionPath::Native);
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = execute(bytes, relative, crate::ExecutionPath::PlayerView);
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output, "{relative}");
}

fn source(name: &str) -> (String, Vec<u8>) {
    let relative = format!("compliance/cases/foundation/05-effects/{name}.mtg");
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let bytes = std::fs::read(root.join(&relative)).unwrap();
    (relative, bytes)
}

fn run(name: &str) -> String {
    let (relative, bytes) = source(name);
    let result = execute(&bytes, &relative, crate::ExecutionPath::Native);
    let output = String::from_utf8(result.output).unwrap();
    assert_eq!(result.code, 0, "{relative}: {output}");
    output
}

#[test]
fn entry_energy_lowers_single_triggers_for_one_and_five_counters() {
    for (amount, bytes) in [
        (
            1,
            include_bytes!("testdata/entry-energy-1-generic.mtg").as_slice(),
        ),
        (
            5,
            include_bytes!("testdata/entry-energy-5-generic.mtg").as_slice(),
        ),
    ] {
        let name = format!("entry-energy-{amount}-generic");
        let mut session = crate::adapter::fixture_session_for_sources(&[bytes]).unwrap();
        let native = session(bytes, &name, crate::ExecutionPath::Native);
        let recipient = session(bytes, &name, crate::ExecutionPath::PlayerView);
        let output = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, 0, "{output}");
        assert_eq!(recipient.code, native.code, "{name}");
        assert_eq!(recipient.output, native.output, "{name}");
        assert!(
            output.contains(&format!("A.counter[\"energy\"] = {amount};")),
            "{output}"
        );
        assert!(!output.contains("B.counter[\"energy\"]"), "{output}");
        assert!(output.contains("$subject.zone = A.hand;"), "{output}");
    }
}

#[test]
fn energy_entry_variants_lock_controller_and_persist_after_source_departure() {
    for amount in [1, 2, 3, 5] {
        let output = run(&format!("entry-energy-{amount}"));
        assert!(
            output.contains(&format!("A.counter[\"energy\"] = {amount};")),
            "{output}"
        );
        assert!(!output.contains("B.counter[\"energy\"]"), "{output}");
        assert!(output.contains("$subject.zone = A.hand;"), "{output}");
    }
    let locked = run("entry-energy-controller-locked");
    assert!(locked.contains("A.counter[\"energy\"] = 2;"), "{locked}");
    assert!(!locked.contains("B.counter[\"energy\"]"), "{locked}");
    assert!(locked.contains("$subject.controller = B;"), "{locked}");
    let output = run("entry-energy-near-miss");
    assert!(!output.contains("counter[\"energy\"]"), "{output}");
}

#[test]
fn energy_cast_pays_declines_stops_at_unaffordable_nonland_and_requires_hand_cast() {
    for (name, energy, hit, land) in [
        ("entry-energy-cast-paid", None, "battlefield", "exile"),
        ("entry-energy-cast-declined", Some(2), "exile", "exile"),
        ("entry-energy-cast-unaffordable", Some(2), "exile", "exile"),
        (
            "entry-energy-without-cast",
            Some(2),
            "A.library",
            "A.library",
        ),
    ] {
        let output = run(name);
        assert!(output.contains(&format!("$hit.zone = {hit};")), "{output}");
        assert!(
            output.contains(&format!("$land.zone = {land};")),
            "{output}"
        );
        assert!(output.contains("$untouched.zone = A.library;"), "{output}");
        if let Some(energy) = energy {
            assert!(
                output.contains(&format!("A.counter[\"energy\"] = {energy};")),
                "{output}"
            );
        } else {
            assert!(!output.contains("A.counter[\"energy\"]"), "{output}");
        }
    }
}

#[test]
fn energy_entry_foundations_agree_through_both_recipient_views() {
    for name in [
        "entry-energy-1",
        "entry-energy-2",
        "entry-energy-3",
        "entry-energy-5",
        "entry-energy-near-miss",
        "entry-energy-controller-locked",
    ] {
        let (relative, bytes) = source(name);
        compare(&relative, &bytes);
    }
}

#[test]
fn energy_cast_foundations_agree_through_recipient_continuations() {
    for name in [
        "entry-energy-cast-paid",
        "entry-energy-cast-declined",
        "entry-energy-cast-unaffordable",
        "entry-energy-without-cast",
    ] {
        let (relative, bytes) = source(name);
        compare(&relative, &bytes);
    }
}
