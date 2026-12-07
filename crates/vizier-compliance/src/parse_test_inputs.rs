// Canonical compliance inputs shared by parser assertions.
const BOLT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
));
const LOCAL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/spec/vectors/valid/local-choice.mtg"
));
const ACTIVATED_DAMAGE: &str = include_str!("testdata/activated-compound-damage-original.mtg");
const ACTIVATED_DRAW: &str = include_str!("testdata/activated-draw-parser.mtg");
const ACTIVATED_TAP: &str = include_str!("testdata/parse-activated-tap.mtg");
const ATTACHED_UNTAP: &str =
    include_str!("testdata/activated-attached-untap-once-each-turn-original.mtg");
const ACTIVATED_COLOR_DESTROY: &str =
    include_str!("testdata/parse-activated-colored-destroy-original.mtg");
const ACTIVATED_COLOR_COUNTER: &str =
    include_str!("testdata/activated-counters-colored-spell-original.mtg");
const CHOSEN_X_COUNTER: &str = include_str!("testdata/chosen-x-counter-parser.mtg");
const PAID_MANA: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/spec/vectors/valid/typed-local-operations.mtg"
));
const CHOSEN_X_LIFE: &str = include_str!("testdata/chosen-x-life-gain.mtg");
const CHOSEN_X_PUMP: &str = include_str!("testdata/chosen-x-pump-original.mtg");
const REPEATABLE_PREVENTION: &str =
    include_str!("testdata/repeatable-paid-prevention-special-action-original.mtg");
const MASS_DAMAGE_WITHOUT_KEYWORD: &str =
    include_str!("testdata/mass-damage-without-keyword-original.mtg");
const MASS_DAMAGE_WITH_KEYWORD: &str =
    include_str!("testdata/mass-damage-with-keyword-original.mtg");
const REGENERATION: &str = include_str!("testdata/parse-regeneration.mtg");
const DESTROY_WITHOUT_REGENERATION: &str =
    include_str!("testdata/parse-destroy-target-without-regeneration.mtg");
const DESTROY_ALL_WITHOUT_REGENERATION: &str =
    include_str!("testdata/parse-destroy-all-without-regeneration.mtg");
const CONSTRAINED_DESTROY: &str =
    include_str!("testdata/constrained-destroy-accepts-matching-creature-original.mtg");
const COMPOUND_EXILE: &str = include_str!("testdata/parse-compound-exile.mtg");
const UNBLOCKED_DAMAGE_REDIRECTION: &str =
    include_str!("testdata/unblocked-damage-redirects-to-untapped-source-original.mtg");
const UPKEEP_ATTACHED_DAMAGE: &str =
    include_str!("testdata/upkeep-attached-controller-damage-original.mtg");
const EARTHBIND_TRIGGER: &str = include_str!("testdata/earthbind-trigger-original.mtg");
const SPELL_CAST_OPTIONAL_DRAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/testdata/spell-cast-optional-draw-original.mtg"
));
const UPKEEP_ACTIVE_PLAYER_DAMAGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/testdata/upkeep-active-player-damage-original.mtg"
));
const UPKEEP_PAY_OR_SACRIFICE: &str =
    include_str!("testdata/upkeep-payment-preserves-source-original.mtg");
const UPKEEP_PAY_OR_DAMAGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/testdata/upkeep-pay-or-damage-original.mtg"
));
const DRAW_STEP_ACTIVE_PLAYER_DRAW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/testdata/draw-step-active-player-draw-original.mtg"
));
const UPKEEP_PAY_TO_UNTAP_SOURCE: &str =
    include_str!("testdata/upkeep-payment-untaps-source-original.mtg");
const DRAW_STEP_TAPPED_SOURCE_DAMAGE: &str =
    include_str!("testdata/draw-step-tapped-source-damages-controller-original.mtg");
// The parser test inspects and mutates this exact local operation.
const LAND_AURA: &str = include_str!("testdata/aura-enchant-land-attaches-original.mtg");
const ARTIFACT_AURA: &str = include_str!("testdata/aura-enchant-artifact-attaches-original.mtg");
const CONTROL_AURA: &str = include_str!("testdata/aura-controls-attached-permanent-original.mtg");
const ENTERS_TAPPED: &str = include_str!("testdata/permanent-enters-tapped-original.mtg");
const ACTIVATED_DESTROY_ALL: &str =
    include_str!("testdata/activated-destroys-all-permanent-types-original.mtg");
const MODAL_BLAST: &str =
    include_str!("testdata/modal-blast-destroys-colored-permanent-original.mtg");
const PROTECTION: &str = include_str!("testdata/protection-target-review.mtg");
const WARD_PROTECTION: &str = include_str!("testdata/ward-source-exemption-original.mtg");
const WALL_ONLY_BLOCKING: &str =
    include_str!("testdata/attached-blockable-only-by-wall-allows-wall-original.mtg");
const WALL_DEFENDER_EXCEPTION: &str =
    include_str!("testdata/attached-wall-ignores-defender-original.mtg");
const CHARACTERISTIC_COUNTS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../compliance/cases/foundation/05-effects/characteristic-defining-counts.mtg"
));
const ATTACK_LAND_RESTRICTION: &str =
    include_str!("testdata/attack-restriction-allows-matching-defender-land-original.mtg");
const STATE_SACRIFICE_TRIGGER: &str =
    include_str!("testdata/parse-state-trigger-sacrifices-source-without-subtype.mtg");
