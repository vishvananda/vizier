//! An Aura that gives its controller control of the land it enchants.
//!
//! The paired set case proves the control change. These counterexamples fence
//! the attachment: the Aura enchants only lands, and the control contribution
//! follows the land rather than its original controller.

use crate::execute_source;

/// `board` lists the opposing permanents and `target` is the enchant target.
fn source(board: &str, target: &str) -> Vec<u8> {
    format!(
        r#"compliance = 3;
id = "local.attached-land";
case = "control of an enchanted land";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["local"];
covers = ["303.4a", "613.1b"];

definitions {{
  card @conquer {{
    name = "Local Conquer";
    mana_cost = [colored red 1];
    types = [enchantment];
    subtypes = [aura];
    abilities {{
      spell aura_enchant_land;
      static set_controller source_controller where attached_land;
    }}
  }}
  card @land {{ name = "Local Land"; types = [land]; }}
  card @creature {{ name = "Local Creature"; types = [creature]; power = 1; toughness = 1; }}
}}

state {{
{board}
  mana A = {{ red: 1 }};
}}

actions {{
  A cast "Local Conquer" as $conquer targeting {target};
}}
"#
    )
    .into_bytes()
}

fn run(board: &str, target: &str) -> (u8, String) {
    let result = execute_source(&source(board, target), "attached-land.mtg");
    (result.code, String::from_utf8_lossy(&result.output).into())
}

pub(super) fn control_of_the_enchanted_land_moves_to_the_aura_controller() {
    let (code, output) = run(
        "  card @land as $land { owner = B; controller = B; zone = battlefield; }",
        "$land",
    );
    assert_eq!(code, 0, "{output}");
    assert!(output.contains("$land.controller = A;"), "{output}");
    assert!(output.contains("$land.owner = B;"), "{output}");
    assert!(output.contains("$conquer.zone = battlefield;"), "{output}");
}

pub(super) fn the_aura_cannot_enchant_a_permanent_that_is_not_a_land() {
    let (code, output) = run(
        "  card @creature as $creature { owner = B; controller = B; zone = battlefield; }",
        "$creature",
    );
    assert_ne!(code, 0, "{output}");
}

/// A land already controlled by the Aura's controller stays with them, so the
/// contribution reads the attachment rather than a change of controller.
pub(super) fn enchanting_an_own_land_keeps_its_controller() {
    let (code, output) = run(
        "  card @land as $land { owner = A; controller = A; zone = battlefield; }",
        "$land",
    );
    assert_eq!(code, 0, "{output}");
    assert!(output.contains("$land.controller = A;"), "{output}");
}
