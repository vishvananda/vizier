//! Costs, payments, mana, permissions and rule changes: each test states an
//! accepted reading and near readings that must still refuse.
use super::context::NodeCapability;
use super::tests::audit;

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

const MORPH: &str = "(You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, create X 1/1 red Goblin creature tokens.";
const CYCLING: &str =
    "When you cycle this card, create an X/X blue Shark creature token with flying.";

#[test]
fn a_turned_face_up_trigger_reads_the_x_of_the_morph_cost() {
    lowers("Creature", &format!("Morph {{X}}{{X}}{{R}} {MORPH}"));
    refuses(
        "Creature",
        &format!("Morph {{1}}{{R}} {MORPH}"),
        NodeCapability::Engine("an X that this program does not hold"),
    );
}

#[test]
fn a_cycling_trigger_reads_the_x_of_the_cycling_cost() {
    lowers(
        "Enchantment",
        &format!(
            "Cycling {{X}}{{1}}{{U}} ({{X}}{{1}}{{U}}, Discard this card: Draw a card.)\n{CYCLING}"
        ),
    );
    refuses(
        "Enchantment",
        &format!("Cycling {{2}} ({{2}}, Discard this card: Draw a card.)\n{CYCLING}"),
        NodeCapability::Engine("record of the X of an activated ability"),
    );
}

#[test]
fn a_cost_of_x_random_discards_takes_any_card() {
    let body = "Each player sacrifices X lands of their choice. Node Probe deals X damage to each creature.";
    let cost = "As an additional cost to cast this spell, discard X cards at random.";
    lowers("Sorcery", &format!("{cost}\n{body}"));
}

#[test]
fn a_kicker_cost_of_mana_and_a_component() {
    let body = "Destroy target land. If this spell was kicked, destroy another target land.";
    lowers(
        "Sorcery",
        &format!("Kicker\u{2014}{{2}}{{R}}, Sacrifice a land.\n{body}"),
    );
    refuses(
        "Sorcery",
        &format!("Kicker\u{2014}{{2}}{{R}}, Discard a card.\n{body}"),
        NodeCapability::Engine("a kicker cost that takes a card from a hidden zone"),
    );
    refuses(
        "Sorcery",
        &format!("Kicker\u{2014}{{X}}, Sacrifice a land.\n{body}"),
        NodeCapability::Engine("a kicker cost with X beside a component"),
    );
}

#[test]
fn each_player_has_hexproof() {
    lowers("Enchantment", "Players have hexproof.");
    refuses(
        "Enchantment",
        "Your opponents have hexproof.",
        NodeCapability::Engine("hexproof of this player set"),
    );
}

#[test]
fn a_life_gain_rule_with_a_condition() {
    lowers(
        "Artifact",
        "If you would gain life while you have 5 or less life, you gain twice that much life instead.",
    );
}
