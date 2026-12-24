//! Untapped permanents for the inline scripts of this crate's tests.
//!
//! Declared mana ends with its step (rule 500.5), so a payment in a later
//! step taps lands.
use std::fmt::Write as _;

/// Battlefield lines for the card called `name`. The aliases are `$ALIAS_N`,
/// one for each number.
pub(crate) fn named(
    player: &str,
    name: &str,
    alias: &str,
    numbers: impl IntoIterator<Item = usize>,
) -> String {
    identified(player, &format!("\"{name}\""), alias, numbers)
}

/// Battlefield lines for a card with the script identity `identity`: a
/// quoted name, or `oracle "ID"`.
pub(crate) fn identified(
    player: &str,
    identity: &str,
    alias: &str,
    numbers: impl IntoIterator<Item = usize>,
) -> String {
    let mut lines = String::new();
    for number in numbers {
        write!(
            lines,
            "\n  card {identity} as ${alias}_{number} {{ owner = {player}; controller = {player}; zone = battlefield; }}"
        )
        .expect("a string takes each line");
    }
    lines
}
