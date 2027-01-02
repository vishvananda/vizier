//! An observer of the act of turning a permanent face up reads the permanent
//! that the act names, which another player controls.
use super::variant_layout_tests::run;

/// The counter of "it" goes to the turned permanent, and the counter of the
/// source to the source. The player who acts is not the controller of the
/// permanent, and a watcher of lands stays silent (rules 603.2 and 708.8).
#[test]
fn an_observer_does_not_take_its_source_for_the_turned_permanent() {
    let output = run(
        include_str!("testdata/local-turned-permanent.mtg"),
        include_str!("testdata/local-turned-permanent.check"),
    );
    for absent in [
        "$goat.counter[\"charge\"]",
        "$own.counter[\"+1/+1\"]",
        "$named.counter[",
    ] {
        assert!(!output.contains(absent), "{absent}\n{output}");
    }
}
