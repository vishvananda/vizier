#[cfg(test)]
#[path = "rules_profile_airbend.rs"]
mod airbend;
#[cfg(test)]
#[path = "rules_profile_artifact_name_group.rs"]
mod artifact_name_group;
#[path = "rules_profile_attack_player.rs"]
mod attack_player;
#[path = "rules_profile_backlog.rs"]
mod backlog;
#[path = "rules_profile_designations.rs"]
mod designations;
#[path = "rules_profile_eternalize.rs"]
mod eternalize;
#[path = "rules_profile_extort.rs"]
mod extort;
#[path = "rules_profile_licid.rs"]
mod licid;
#[path = "rules_profile_mechanics.rs"]
mod mechanics;
#[path = "rules_profile_meld.rs"]
mod meld;
use designations::DESIGNATIONS_SUPPORTED_RULESET;
#[path = "rules_profile_cipher.rs"]
mod cipher;
#[path = "rules_profile_initiative.rs"]
mod initiative;
use initiative::{INITIATIVE_DEFAULT_RULESET, INITIATIVE_SUPPORTED_RULESET};
#[path = "rules_profile_job_select.rs"]
mod job_select;
#[path = "rules_profile_kicked_entry.rs"]
mod kicked_entry;
use kicked_entry::KICKED_ENTRY_CORE_RULESET;
#[path = "rules_profile_awaken.rs"]
mod awaken;
use awaken::AWAKEN_DEFAULT_CORE_RULESET;
#[path = "rules_profile_learn.rs"]
mod learn;
#[path = "rules_profile_renown.rs"]
mod renown;
use learn::LEARN_SUPPORTED_CORE_RULESET;
#[path = "rules_profile_miracle.rs"]
mod miracle;
use miracle::MIRACLE_CORE_RULESET;
#[path = "rules_profile_myriad.rs"]
mod myriad;
use myriad::MYRIAD_SUPPORTED_CORE_RULESET;
#[path = "rules_profile_backup.rs"]
mod backup;
use backup::BACKUP_SUPPORTED_CORE_RULESET;
#[path = "rules_profile_bolster.rs"]
mod bolster;
use bolster::{BOLSTER_CORE_RULESET, BOLSTER_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_discover.rs"]
mod discover;
use discover::{DISCOVER_CORE_RULESET, DISCOVER_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_embalm.rs"]
mod embalm;
use embalm::{
    EMBALM_DEFAULT_CORE_RULESET, EMBALM_SUPPORTED_CORE_RULESET, HIDEAWAY_SUPPORTED_CORE_RULESET,
};
#[path = "rules_profile_flip.rs"]
mod flip;
use flip::{FLIP_ANALYSIS_CORE_RULESET, FLIP_DEFAULT_CORE_RULESET, FLIP_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_batch.rs"]
mod batch;
use batch::{
    ASCEND_SUPPORTED_CORE_RULESET, BATCH_ANALYSIS_CORE_RULESET, BATCH_DEFAULT_CORE_RULESET,
    BATCH_SUPPORTED_CORE_RULESET,
};

#[path = "rules_profile_clash.rs"]
mod clash;
use clash::{CLASH_CORE_RULESET, CLASH_SUPPORTED_CORE_RULESET};

const WATERBEND_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    25, 24, 120, 227, 247, 115, 76, 87, 237, 132, 106, 247, 253, 139, 71, 236, 189, 95, 165, 208,
    104, 178, 149, 243, 108, 34, 8, 221, 18, 47, 44, 198,
]);
#[path = "rules_profile_blight.rs"]
mod blight;
use blight::{BLIGHT_DEFAULT_CORE_RULESET, BLIGHT_SUPPORTED_CORE_RULESET};

#[path = "rules_profile_integrated.rs"]
mod integrated;
use integrated::{
    CLASS_MONSTROSITY_SUPPORTED_CORE_RULESET, INTEGRATED_ANALYSIS_CORE_RULESET,
    INTEGRATED_DEFAULT_CORE_RULESET, INTEGRATED_SUPPORTED_CORE_RULESET,
};

#[path = "rules_profile_voting.rs"]
mod voting;
use vizier_core::Hash256;
use vizier_rules::{RulesetBuilder, SemanticDescriptor, SemanticNamespace};

use crate::CardPack;

use super::CombatAnalysisError;

// The native analysis profile still checks each admitted definition's capabilities.
// Preserve frozen artifact fingerprints while admitting the attached-effect core.
const ATTACHED_EFFECTS_CORE_RULESET: Hash256 = Hash256([
    241, 94, 227, 48, 14, 162, 169, 112, 68, 210, 41, 13, 117, 182, 177, 140, 175, 64, 103, 180,
    74, 68, 240, 170, 206, 251, 23, 186, 185, 87, 23, 55,
]);

// The unified registry preserves main's tags before appending the attached actions.
const UNIFIED_ATTACHED_EFFECTS_CORE_RULESET: Hash256 = Hash256([
    16, 137, 97, 196, 160, 9, 70, 180, 205, 229, 21, 185, 87, 102, 166, 226, 50, 189, 75, 159, 12,
    15, 24, 147, 178, 186, 127, 45, 133, 128, 58, 220,
]);

const UNIFIED_ATTACHED_EFFECTS_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    118, 84, 60, 94, 218, 179, 240, 91, 98, 213, 72, 11, 3, 177, 48, 40, 148, 108, 167, 240, 9,
    118, 136, 103, 61, 247, 222, 222, 238, 26, 174, 108,
]);

const UNIFIED_ATTACHED_EFFECTS_STABLE_CORE_RULESET: Hash256 = Hash256([
    111, 34, 25, 47, 255, 225, 88, 233, 56, 17, 73, 147, 196, 134, 80, 199, 53, 216, 178, 100, 87,
    134, 137, 26, 29, 96, 243, 75, 33, 162, 187, 35,
]);

#[path = "rules_profile_entry_mill.rs"]
mod entry_mill;
use entry_mill::{ENTRY_MILL_DEFAULT_CORE_RULESET, ENTRY_MILL_SUPPORTED_CORE_RULESET};

#[path = "rules_profile_firebending.rs"]
mod firebending;
use firebending::{FIREBENDING_DEFAULT_CORE_RULESET, FIREBENDING_SUPPORTED_CORE_RULESET};

#[path = "rules_profile_offspring.rs"]
mod offspring;
use offspring::{OFFSPRING_DEFAULT_CORE_RULESET, OFFSPRING_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_hand_discard.rs"]
mod hand_discard;

#[path = "rules_profile_plot.rs"]
mod plot;
use plot::{PLOT_CORE_RULESET, PLOT_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_populate.rs"]
mod populate;
use populate::{POPULATE_CORE_RULESET, POPULATE_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_reconfigure.rs"]
mod reconfigure;
use reconfigure::RECONFIGURE_CORE_RULESET;
#[path = "rules_profile_soulbond.rs"]
mod soulbond;
use soulbond::{SOULBOND_CORE_RULESET, SOULBOND_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_warp.rs"]
mod warp;
use warp::{WARP_DEFAULT_CORE_RULESET, WARP_SUPPORTED_CORE_RULESET};
#[path = "rules_profile_living_weapon.rs"]
mod living_weapon;
use living_weapon::{LIVING_WEAPON_DEFAULT_RULESET, LIVING_WEAPON_SUPPORTED_RULESET};

#[path = "rules_profile_megamorph.rs"]
mod megamorph;
use megamorph::MEGAMORPH_SUPPORTED_CORE_RULESET;
// The supported catalog adds saddle and inspected-library manifest capabilities.
// Definition admission still checks each mechanic's declared capabilities.
const SADDLE_MANIFEST_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    98, 128, 223, 66, 220, 213, 254, 17, 116, 37, 141, 19, 110, 239, 111, 235, 164, 130, 180, 146,
    81, 68, 5, 238, 147, 8, 206, 160, 183, 129, 82, 248,
]);
const INTEGRATED_CARD_FAMILIES_CORE_RULESET: Hash256 = Hash256([
    71, 214, 245, 229, 83, 244, 144, 184, 43, 152, 175, 70, 145, 111, 224, 65, 47, 139, 9, 143, 44,
    44, 102, 68, 143, 123, 168, 156, 85, 55, 207, 23,
]);

const INTEGRATED_CARD_FAMILIES_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    70, 47, 226, 120, 105, 252, 80, 167, 180, 243, 7, 123, 78, 63, 205, 227, 164, 191, 158, 241,
    251, 202, 23, 12, 37, 244, 194, 225, 244, 173, 12, 105,
]);

const COMBINED_MECHANICS_CORE_RULESET: Hash256 = Hash256([
    234, 196, 38, 184, 40, 164, 122, 57, 138, 235, 215, 127, 97, 58, 179, 118, 64, 177, 164, 49,
    55, 95, 65, 210, 80, 207, 12, 163, 63, 65, 154, 184,
]);

const COMBINED_MECHANICS_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    23, 189, 39, 92, 213, 166, 226, 86, 136, 40, 106, 95, 14, 121, 191, 227, 204, 0, 176, 229, 31,
    20, 209, 41, 50, 95, 236, 17, 175, 15, 204, 67,
]);

// Typed dungeon room dependencies extend the reviewed core capability set.
const DUNGEON_DEPENDENCIES_CORE_RULESET: Hash256 = Hash256([
    39, 19, 125, 233, 92, 194, 99, 183, 64, 139, 62, 4, 135, 63, 179, 128, 179, 101, 32, 149, 178,
    88, 223, 212, 33, 216, 60, 129, 61, 170, 135, 154,
]);

const DUNGEON_DEPENDENCIES_DEFAULT_RULESET: Hash256 = Hash256([
    94, 38, 39, 210, 214, 237, 77, 113, 51, 15, 41, 197, 133, 174, 57, 200, 105, 63, 159, 137, 228,
    213, 180, 136, 74, 130, 123, 50, 35, 111, 150, 11,
]);

const VENTURE_DEFAULT_RULESET: Hash256 = Hash256([
    79, 195, 175, 27, 217, 221, 206, 94, 248, 22, 82, 112, 46, 234, 20, 138, 147, 27, 27, 85, 1,
    54, 179, 111, 29, 113, 246, 213, 158, 196, 225, 203,
]);

const MERGED_DUNGEON_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    2, 101, 129, 161, 146, 79, 27, 247, 193, 94, 244, 201, 63, 224, 49, 217, 119, 249, 139, 121,
    53, 196, 194, 227, 67, 116, 188, 224, 6, 79, 72, 129,
]);

// The current main capability inventory with the same typed dungeon dependencies.
const CURRENT_DUNGEON_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    73, 220, 89, 139, 57, 177, 227, 230, 40, 137, 85, 96, 141, 22, 187, 124, 222, 145, 108, 112,
    54, 215, 114, 171, 144, 117, 38, 142, 147, 146, 145, 146,
]);

// Exploit's shared action extends the current supported capability inventory.
const EXPLOIT_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    107, 124, 36, 238, 242, 69, 71, 137, 152, 34, 12, 96, 130, 180, 219, 122, 78, 151, 100, 95,
    138, 61, 238, 42, 241, 45, 144, 196, 32, 67, 142, 25,
]);

const MERGED_DUNGEON_CORE_RULESET: Hash256 = Hash256([
    225, 102, 216, 5, 73, 143, 210, 211, 40, 165, 9, 2, 10, 160, 13, 168, 65, 104, 180, 210, 118,
    38, 134, 80, 25, 72, 183, 28, 199, 103, 244, 41,
]);

// Stable capability registry for the IR 116 Oracle Grammar analysis packs.
const ORACLE_GRAMMAR_CORE_RULESET: Hash256 = Hash256([
    111, 178, 120, 255, 127, 115, 238, 75, 53, 182, 128, 85, 61, 0, 22, 254, 247, 78, 6, 12, 39,
    64, 40, 61, 161, 37, 185, 26, 116, 145, 135, 191,
]);

// Full default capability registry used by source-compiled packs.
const ORACLE_GRAMMAR_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    220, 70, 176, 98, 67, 192, 178, 171, 53, 5, 236, 161, 186, 39, 141, 255, 49, 101, 197, 182,
    168, 243, 185, 154, 127, 181, 194, 207, 13, 116, 193, 122,
]);

// Exact capability registry of the published supported cardpack.
const ORACLE_GRAMMAR_PUBLISHED_CORE_RULESET: Hash256 = Hash256([
    230, 197, 2, 183, 44, 7, 130, 7, 214, 46, 74, 246, 50, 21, 210, 105, 77, 200, 237, 116, 11,
    143, 54, 247, 111, 127, 74, 162, 36, 107, 170, 244,
]);

// The combined main and dungeon registry preserves main's action tags.
const MERGED_VENTURE_DEFAULT_RULESET: Hash256 = Hash256([
    145, 50, 180, 114, 113, 40, 243, 239, 240, 49, 126, 253, 221, 62, 8, 72, 210, 224, 155, 2, 40,
    107, 169, 173, 15, 44, 231, 171, 44, 100, 115, 173,
]);

// Pins the engine native registry, capabilities and rules version, separately
// from the per-pack vocabulary of names/subtypes/keywords.
const CORE_RULESET: Hash256 = Hash256([
    180, 244, 42, 68, 225, 125, 83, 123, 177, 253, 75, 200, 46, 45, 51, 199, 22, 34, 253, 16, 151,
    185, 50, 246, 105, 32, 13, 103, 193, 75, 103, 51,
]);

// The frozen restricted-pool artifact has its own content capability set.
// Keep it admitted as the default ruleset grows with typed actions elsewhere.
const CURRENT_ARTIFACT_CORE_RULESET: Hash256 = Hash256([
    33, 141, 110, 210, 112, 8, 21, 72, 247, 214, 214, 26, 232, 28, 147, 42, 51, 137, 253, 52, 66,
    171, 24, 215, 80, 23, 95, 14, 99, 132, 24, 238,
]);

// The expansion consolidation (program IR 101, separate counter identities and typed marked-land and
// counter-duration operands) changes every compiled program, so packs rebuilt on it carry this fingerprint.
const CONSOLIDATED_CORE_RULESET: Hash256 = Hash256([
    241, 24, 22, 48, 151, 77, 5, 77, 151, 246, 244, 132, 203, 95, 130, 99, 175, 43, 95, 135, 57,
    78, 27, 242, 202, 170, 82, 206, 86, 153, 59, 252,
]);

const CURRENT_TYPED_QUERY_CORE_RULESET: Hash256 = Hash256([
    37, 191, 41, 125, 227, 222, 146, 43, 149, 116, 112, 11, 83, 170, 49, 248, 81, 12, 167, 141,
    183, 231, 224, 83, 96, 148, 164, 238, 103, 105, 7, 140,
]);

// Published packs compiled before the typed action retain the former default
// capability fingerprint and remain readable at this boundary.
const PREVIOUS_DEFAULT_CORE_RULESET: Hash256 = Hash256([
    100, 221, 209, 76, 151, 217, 116, 175, 239, 98, 112, 28, 54, 66, 178, 19, 5, 160, 201, 34, 216,
    203, 247, 84, 60, 132, 165, 209, 197, 202, 94, 87,
]);

const FRANKENSTEIN_PREVIOUS_CORE_RULESET: Hash256 = Hash256([
    81, 253, 187, 211, 6, 37, 98, 242, 142, 192, 63, 211, 196, 190, 169, 189, 117, 214, 59, 1, 130,
    113, 123, 39, 14, 69, 217, 143, 131, 53, 140, 236,
]);

const COMBINED_CORE_RULESET: Hash256 = Hash256([
    180, 244, 42, 68, 225, 125, 83, 123, 177, 253, 75, 200, 46, 45, 51, 199, 22, 34, 253, 16, 151,
    185, 50, 246, 105, 32, 13, 103, 193, 75, 103, 51,
]);

// Packs compiled with the card-local coordinated action remain admitted after
// that procedure moved onto the shared each-player resource sequence.
const PRE_GENERALIZED_STAGED_PROCEDURES_CORE_RULESET: Hash256 = Hash256([
    48, 247, 83, 232, 157, 227, 140, 249, 39, 90, 129, 192, 225, 191, 92, 64, 218, 124, 168, 8,
    153, 182, 183, 230, 115, 226, 146, 139, 78, 234, 254, 2,
]);

// Packs compiled before the combined ICE/FEM registrations retain the former
// default capability fingerprint and remain readable at this boundary.
const PRE_ICE_FEM_CORE_RULESET: Hash256 = Hash256([
    184, 8, 250, 104, 178, 36, 1, 79, 209, 123, 136, 152, 246, 119, 21, 119, 140, 37, 20, 133, 168,
    64, 67, 71, 179, 57, 230, 227, 11, 158, 94, 115,
]);

const PRE_LEG_BATCH_CORE_RULESET: Hash256 = Hash256([
    155, 80, 211, 133, 149, 201, 14, 83, 0, 232, 203, 105, 159, 167, 219, 29, 211, 219, 131, 2, 86,
    17, 219, 82, 106, 139, 119, 59, 131, 156, 133, 45,
]);

const PRE_CARD_CAPABILITY_BATCH_CORE_RULESET: Hash256 = Hash256([
    115, 32, 126, 54, 46, 127, 43, 159, 221, 255, 232, 134, 100, 209, 239, 93, 42, 247, 240, 161,
    222, 161, 119, 137, 35, 38, 67, 109, 199, 178, 221, 205,
]);

const CURRENT_CORE_RULESET: Hash256 = Hash256([
    250, 230, 67, 38, 142, 8, 63, 182, 44, 131, 201, 77, 78, 160, 233, 45, 234, 197, 63, 254, 204,
    67, 253, 90, 227, 250, 192, 177, 136, 74, 116, 88,
]);

// The previous core lacks the typed action for Storm spell copies.
const PRE_STORM_CORE_RULESET: Hash256 = Hash256([
    189, 65, 94, 235, 56, 14, 244, 64, 85, 207, 23, 163, 88, 38, 74, 193, 51, 139, 118, 175, 144,
    211, 165, 244, 39, 165, 93, 124, 78, 99, 194, 104,
]);

const PROLIFERATE_CORE_RULESET: Hash256 = Hash256([
    46, 146, 29, 77, 154, 72, 5, 193, 139, 61, 229, 249, 229, 211, 130, 150, 198, 29, 124, 225,
    104, 98, 27, 177, 243, 138, 146, 82, 83, 29, 133, 83,
]);

// Before the Equip attachment action, the default core had this fingerprint.
const PRE_EQUIP_CORE_RULESET: Hash256 = Hash256([
    238, 216, 145, 163, 81, 80, 211, 31, 49, 71, 235, 247, 108, 123, 87, 19, 211, 205, 28, 114, 9,
    84, 170, 129, 110, 222, 83, 158, 222, 117, 243, 251,
]);

// The supported playtest pack includes the integrated LEG capability set.
// Declared-inventory analysis remains closed over the caller's admitted card
// definitions, so unrelated catalog mechanics do not widen its executable set.
const INTEGRATED_LEG_DECLARED_CORE_RULESET: Hash256 = Hash256([
    112, 150, 179, 66, 88, 214, 11, 43, 5, 103, 236, 160, 176, 9, 192, 112, 6, 94, 19, 36, 218,
    146, 141, 10, 149, 179, 149, 1, 37, 89, 141, 44,
]);

// The supported playtest pack after the integrated LEG packet capabilities.
const CURRENT_SUPPORTED_PLAYTEST_CORE_RULESET: Hash256 = Hash256([
    224, 71, 65, 200, 186, 35, 132, 77, 37, 128, 177, 199, 52, 8, 68, 209, 224, 7, 29, 80, 99, 121,
    223, 12, 193, 251, 157, 54, 89, 229, 136, 23,
]);

// The expanded supported pack registers transform, scry and equip actions.
// Declared analysis still admits only the caller's restricted definitions.
const EXPANDED_SUPPORTED_PLAYTEST_CORE_RULESET: Hash256 = Hash256([
    241, 239, 138, 57, 83, 93, 11, 146, 235, 51, 202, 40, 50, 94, 89, 223, 186, 43, 165, 164, 62,
    85, 106, 121, 177, 120, 54, 4, 79, 36, 249, 104,
]);

// Fight and investigate extend the supported catalog's ruleset. Declared
// analysis still admits only definitions in the caller's public decklists.
const FIGHT_INVESTIGATE_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    127, 6, 187, 6, 250, 113, 128, 186, 21, 133, 245, 65, 186, 1, 219, 52, 216, 184, 249, 101, 59,
    20, 237, 95, 91, 69, 161, 158, 254, 119, 219, 123,
]);

// The refreshed supported catalog includes proliferate while declared
// analysis remains limited to the caller's admitted definitions.
const PROLIFERATE_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    224, 196, 92, 212, 131, 177, 31, 143, 210, 65, 79, 108, 154, 227, 159, 219, 185, 112, 184, 60,
    200, 221, 188, 193, 98, 236, 106, 229, 131, 136, 156, 43,
]);

// The integrated foundations add explore to the supported pack's core.
// Declared analysis continues to reject abilities outside its admitted pool.
const INTEGRATED_FOUNDATION_CORE_RULESET: Hash256 = Hash256([
    200, 209, 93, 189, 211, 59, 102, 87, 218, 221, 182, 43, 76, 155, 89, 156, 106, 153, 1, 174,
    172, 126, 163, 192, 97, 32, 41, 40, 148, 164, 149, 12,
]);

// The current supported catalog adds the shared typed amass action.
const AMASS_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    6, 193, 185, 34, 133, 96, 41, 0, 243, 81, 99, 8, 101, 104, 3, 122, 189, 234, 213, 181, 64, 66,
    107, 77, 196, 236, 160, 157, 127, 213, 100, 37,
]);

// The integrated supported catalog adds madness and connive to its typed core.
const CONNIVE_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    157, 69, 75, 161, 6, 72, 138, 153, 43, 19, 87, 231, 12, 147, 10, 25, 199, 62, 77, 179, 116,
    248, 219, 223, 161, 7, 175, 8, 41, 0, 215, 38,
]);

// Manifest, unearth and the controlled basic-land-type query extend the
// supported catalog's core. Declared analysis still checks each admitted ability.
const MANIFEST_UNEARTH_DOMAIN_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    208, 166, 18, 91, 230, 20, 193, 178, 142, 81, 153, 92, 213, 129, 59, 99, 2, 208, 107, 59, 12,
    149, 233, 214, 124, 247, 14, 37, 171, 13, 168, 46,
]);

// The supported catalog now also includes the shared prepared action.
// Disguise adds the shared turn-face-up action to the supported catalog.
const DISGUISE_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    147, 47, 101, 64, 209, 42, 74, 117, 149, 11, 21, 20, 131, 70, 107, 32, 177, 116, 250, 222, 164,
    107, 137, 82, 197, 208, 246, 162, 223, 236, 208, 159,
]);

const PREPARED_SUPPORTED_CORE_RULESET: Hash256 = Hash256([
    233, 154, 56, 50, 171, 89, 20, 70, 72, 98, 139, 22, 99, 234, 226, 113, 65, 158, 145, 8, 241,
    84, 103, 186, 60, 238, 227, 50, 84, 128, 84, 46,
]);

const PRE_GENERIC_RELOCATION_CORE_RULESET: Hash256 = Hash256([
    72, 62, 147, 35, 10, 86, 233, 41, 189, 199, 255, 132, 8, 57, 90, 243, 152, 161, 13, 118, 130,
    245, 66, 214, 130, 5, 77, 35, 175, 197, 129, 74,
]);

// Packs compiled before this FEM batch retain the former default capability
// fingerprint and remain valid at this read boundary.
const PRE_FEM_BATCH_CORE_RULESET: Hash256 = Hash256([
    134, 29, 63, 221, 195, 140, 59, 120, 175, 84, 217, 192, 15, 117, 72, 194, 86, 150, 104, 19, 76,
    232, 36, 73, 89, 223, 146, 74, 206, 200, 2, 140,
]);

const PRE_COMBINED_FEM_CORE_RULESET: Hash256 = Hash256([
    50, 83, 181, 13, 120, 210, 119, 10, 76, 174, 69, 50, 142, 64, 12, 157, 169, 132, 124, 167, 113,
    56, 255, 253, 255, 117, 211, 128, 82, 28, 41, 117,
]);

const PRE_COUNTER_PAYMENT_CORE_RULESET: Hash256 = Hash256([
    109, 217, 61, 35, 114, 54, 75, 207, 205, 227, 100, 91, 208, 68, 140, 11, 29, 249, 80, 156, 105,
    96, 139, 1, 36, 198, 137, 46, 7, 196, 54, 200,
]);

const PRE_INTEGRATION_CORE_RULESET: Hash256 = Hash256([
    127, 44, 177, 144, 102, 140, 137, 174, 2, 163, 83, 95, 207, 37, 193, 80, 175, 163, 223, 209,
    153, 160, 157, 12, 187, 241, 2, 248, 89, 198, 114, 128,
]);

const INSPECTION_PACKET_CORE_RULESET: Hash256 = Hash256([
    182, 82, 182, 67, 180, 215, 177, 254, 25, 174, 216, 116, 6, 156, 220, 48, 154, 117, 16, 184,
    60, 167, 84, 173, 101, 218, 114, 15, 234, 168, 137, 65,
]);

const INTEGRATED_PACK_CORE_RULESET: Hash256 = Hash256([
    48, 204, 101, 171, 67, 121, 101, 200, 53, 93, 136, 18, 181, 97, 80, 26, 168, 10, 232, 139, 179,
    79, 78, 144, 34, 105, 227, 181, 36, 247, 126, 165,
]);

const EROSION_PACKET_CORE_RULESET: Hash256 = Hash256([
    93, 249, 24, 48, 206, 141, 251, 51, 140, 208, 150, 170, 161, 3, 116, 86, 118, 96, 122, 241,
    110, 65, 162, 186, 92, 44, 186, 62, 66, 63, 16, 158,
]);

const MERGE_TARGET_CORE_RULESET: Hash256 = Hash256([
    225, 38, 202, 113, 190, 78, 2, 225, 42, 65, 64, 188, 176, 93, 6, 53, 38, 234, 217, 238, 132,
    228, 17, 100, 244, 178, 219, 215, 159, 30, 248, 10,
]);

const PACKET_CORE_RULESET: Hash256 = Hash256([
    65, 85, 104, 161, 207, 0, 4, 34, 144, 225, 12, 84, 150, 23, 25, 89, 228, 140, 189, 61, 250,
    120, 100, 135, 73, 30, 124, 153, 81, 202, 201, 234,
]);

const PREVIOUS_CORE_RULESET: Hash256 = Hash256([
    16, 197, 168, 120, 35, 58, 209, 89, 107, 113, 247, 66, 246, 83, 141, 66, 49, 67, 192, 81, 241,
    205, 102, 232, 183, 207, 26, 202, 169, 46, 168, 191,
]);

const EARLIER_DECLARED_CORE_RULESET: Hash256 = Hash256([
    4, 213, 15, 85, 26, 93, 106, 89, 165, 45, 34, 249, 208, 158, 158, 138, 100, 185, 4, 65, 38,
    252, 61, 173, 188, 208, 63, 173, 0, 22, 162, 19,
]);

// Retain the earlier declared-inventory registry while published packs migrate
// through the contiguous core registrations above.
const LEGACY_DECLARED_CORE_RULESET: Hash256 = Hash256([
    145, 47, 111, 194, 234, 40, 89, 75, 131, 173, 166, 248, 179, 115, 171, 95, 15, 91, 215, 59,
    222, 12, 240, 165, 153, 44, 146, 64, 84, 221, 86, 79,
]);

const FRANKENSTEIN_LEGACY_DECLARED_CORE_RULESET: Hash256 = Hash256([
    60, 39, 84, 183, 186, 27, 251, 107, 108, 25, 220, 216, 194, 132, 234, 122, 82, 194, 116, 203,
    238, 243, 72, 124, 193, 119, 30, 121, 122, 148, 92, 88,
]);

pub(super) fn validate(pack: &CardPack) -> Result<(), CombatAnalysisError> {
    debug_assert_eq!(CORE_RULESET, COMBINED_CORE_RULESET);
    if !matches!(
        core_hash(pack)?,
        backlog::DEFAULT_CORE
            | backlog::SUPPORTED_CORE
            | voting::INTEGRATED_SUPPORTED
            | integrated::RECRUIT_SUPPORTED_CORE_RULESET
            | integrated::CLOAK_SUPPORTED_CORE_RULESET
            | licid::DEFAULT
            | licid::SUPPORTED
            | eternalize::DEFAULT
            | KICKED_ENTRY_CORE_RULESET
            | kicked_entry::SUPPORTED
            | awaken::ENERGY_SUPPORTED
            | awaken::INTEGRATED_SUPPORTED
            | awaken::INTEGRATED_DEFAULT
            | AWAKEN_DEFAULT_CORE_RULESET
            | BLIGHT_DEFAULT_CORE_RULESET
            | BLIGHT_SUPPORTED_CORE_RULESET
            | ENTRY_MILL_DEFAULT_CORE_RULESET
            | ENTRY_MILL_SUPPORTED_CORE_RULESET
            | FIREBENDING_DEFAULT_CORE_RULESET
            | FIREBENDING_SUPPORTED_CORE_RULESET
            | BACKUP_SUPPORTED_CORE_RULESET
            | WARP_DEFAULT_CORE_RULESET
            | FLIP_ANALYSIS_CORE_RULESET
            | FLIP_DEFAULT_CORE_RULESET
            | FLIP_SUPPORTED_CORE_RULESET
            | MYRIAD_SUPPORTED_CORE_RULESET
            | SADDLE_MANIFEST_SUPPORTED_CORE_RULESET
            | MEGAMORPH_SUPPORTED_CORE_RULESET
            | OFFSPRING_SUPPORTED_CORE_RULESET
            | renown::RENOWN_SUPPORTED_CORE_RULESET
            | cipher::CIPHER_DEFAULT_CORE_RULESET
            | cipher::CIPHER_SUPPORTED_CORE_RULESET
            | job_select::JOB_SELECT_SUPPORTED_CORE_RULESET
            | DESIGNATIONS_SUPPORTED_RULESET
            | extort::EXTORT_SUPPORTED_RULESET
            | meld::MELD_SUPPORTED_RULESET
            | LIVING_WEAPON_SUPPORTED_RULESET
            | LIVING_WEAPON_DEFAULT_RULESET
            | EMBALM_DEFAULT_CORE_RULESET
            | EMBALM_SUPPORTED_CORE_RULESET
            | HIDEAWAY_SUPPORTED_CORE_RULESET
            | INITIATIVE_SUPPORTED_RULESET
            | INITIATIVE_DEFAULT_RULESET
            | OFFSPRING_DEFAULT_CORE_RULESET
            | WARP_SUPPORTED_CORE_RULESET
            | BOLSTER_CORE_RULESET
            | BOLSTER_SUPPORTED_CORE_RULESET
            | DISCOVER_CORE_RULESET
            | DISCOVER_SUPPORTED_CORE_RULESET
            | BATCH_DEFAULT_CORE_RULESET
            | BATCH_SUPPORTED_CORE_RULESET
            | ASCEND_SUPPORTED_CORE_RULESET
            | BATCH_ANALYSIS_CORE_RULESET
            | POPULATE_CORE_RULESET
            | POPULATE_SUPPORTED_CORE_RULESET
            | UNIFIED_ATTACHED_EFFECTS_CORE_RULESET
            | UNIFIED_ATTACHED_EFFECTS_SUPPORTED_CORE_RULESET
            | UNIFIED_ATTACHED_EFFECTS_STABLE_CORE_RULESET
            | DUNGEON_DEPENDENCIES_CORE_RULESET
            | DUNGEON_DEPENDENCIES_DEFAULT_RULESET
            | VENTURE_DEFAULT_RULESET
            | MERGED_VENTURE_DEFAULT_RULESET
            | MERGED_DUNGEON_CORE_RULESET
            | ORACLE_GRAMMAR_CORE_RULESET
            | ORACLE_GRAMMAR_DEFAULT_CORE_RULESET
            | MERGED_DUNGEON_SUPPORTED_CORE_RULESET
            | CURRENT_DUNGEON_SUPPORTED_CORE_RULESET
            | EXPLOIT_SUPPORTED_CORE_RULESET
            | ATTACHED_EFFECTS_CORE_RULESET
            | INTEGRATED_ANALYSIS_CORE_RULESET
            | INTEGRATED_DEFAULT_CORE_RULESET
            | RECONFIGURE_CORE_RULESET
            | mechanics::CORE
            | hand_discard::CORE
            | mechanics::SUPPORTED
            | mechanics::PRIOR_SUPPORTED
            | MIRACLE_CORE_RULESET
            | SOULBOND_CORE_RULESET
            | SOULBOND_SUPPORTED_CORE_RULESET
            | CLASH_CORE_RULESET
            | CLASH_SUPPORTED_CORE_RULESET
            | WATERBEND_SUPPORTED_CORE_RULESET
            | CURRENT_CORE_RULESET
            | PLOT_CORE_RULESET
            | PLOT_SUPPORTED_CORE_RULESET
            | INTEGRATED_CARD_FAMILIES_CORE_RULESET
            | COMBINED_MECHANICS_CORE_RULESET
            | PRE_STORM_CORE_RULESET
            | PROLIFERATE_CORE_RULESET
            | PRE_EQUIP_CORE_RULESET
            | PRE_CARD_CAPABILITY_BATCH_CORE_RULESET
            | PRE_LEG_BATCH_CORE_RULESET
            | PRE_ICE_FEM_CORE_RULESET
            | PRE_GENERALIZED_STAGED_PROCEDURES_CORE_RULESET
            | PRE_GENERIC_RELOCATION_CORE_RULESET
            | PRE_FEM_BATCH_CORE_RULESET
            | PRE_COMBINED_FEM_CORE_RULESET
            | PRE_COUNTER_PAYMENT_CORE_RULESET
            | COMBINED_CORE_RULESET
            | CURRENT_ARTIFACT_CORE_RULESET
            | CURRENT_TYPED_QUERY_CORE_RULESET
            | CONSOLIDATED_CORE_RULESET
            | PREVIOUS_DEFAULT_CORE_RULESET
            | INTEGRATED_PACK_CORE_RULESET
            | PRE_INTEGRATION_CORE_RULESET
            | EROSION_PACKET_CORE_RULESET
            | INSPECTION_PACKET_CORE_RULESET
            | MERGE_TARGET_CORE_RULESET
            | PACKET_CORE_RULESET
            | PREVIOUS_CORE_RULESET
            | FRANKENSTEIN_PREVIOUS_CORE_RULESET
    ) && !hand_discard::supports_stable_extension(pack)?
        && !attack_player::supports_stable_extension(pack)?
    {
        return Err(CombatAnalysisError::UnsupportedProfile);
    }
    for descriptor in pack.ruleset().semantics() {
        if descriptor.schema_version != 1
            || descriptor.content_hash
                != vizier_content_magic::semantic_descriptor_hash(
                    descriptor.namespace,
                    &descriptor.external_id,
                )
            || !valid_capabilities(pack, descriptor)
        {
            return Err(CombatAnalysisError::UnsupportedProfile);
        }
    }
    Ok(())
}

/// Preserve the pinned core and canonical declarations throughout the catalog.
/// Only declared, admitted definitions can execute. Their mechanics must have
/// exact compiled capability declarations; unrelated static lowering is not a
/// source of executable semantics in this closed profile.
pub(super) fn validate_declared(
    pack: &CardPack,
    definitions: &std::collections::BTreeSet<vizier_content_magic::CardDefId>,
) -> Result<(), CombatAnalysisError> {
    debug_assert_eq!(CORE_RULESET, COMBINED_CORE_RULESET);
    if !matches!(
        core_hash(pack)?,
        backlog::DEFAULT_CORE
            | backlog::SUPPORTED_CORE
            | voting::INTEGRATED_SUPPORTED
            | integrated::RECRUIT_SUPPORTED_CORE_RULESET
            | integrated::CLOAK_SUPPORTED_CORE_RULESET
            | licid::DEFAULT
            | licid::SUPPORTED
            | eternalize::DEFAULT
            | KICKED_ENTRY_CORE_RULESET
            | kicked_entry::SUPPORTED
            | awaken::ENERGY_SUPPORTED
            | awaken::INTEGRATED_SUPPORTED
            | awaken::INTEGRATED_DEFAULT
            | AWAKEN_DEFAULT_CORE_RULESET
            | LEARN_SUPPORTED_CORE_RULESET
            | BLIGHT_DEFAULT_CORE_RULESET
            | BLIGHT_SUPPORTED_CORE_RULESET
            | ENTRY_MILL_DEFAULT_CORE_RULESET
            | ENTRY_MILL_SUPPORTED_CORE_RULESET
            | FIREBENDING_DEFAULT_CORE_RULESET
            | FIREBENDING_SUPPORTED_CORE_RULESET
            | BACKUP_SUPPORTED_CORE_RULESET
            | WARP_DEFAULT_CORE_RULESET
            | FLIP_ANALYSIS_CORE_RULESET
            | FLIP_DEFAULT_CORE_RULESET
            | FLIP_SUPPORTED_CORE_RULESET
            | MYRIAD_SUPPORTED_CORE_RULESET
            | SADDLE_MANIFEST_SUPPORTED_CORE_RULESET
            | MEGAMORPH_SUPPORTED_CORE_RULESET
            | OFFSPRING_SUPPORTED_CORE_RULESET
            | renown::RENOWN_SUPPORTED_CORE_RULESET
            | cipher::CIPHER_DEFAULT_CORE_RULESET
            | cipher::CIPHER_SUPPORTED_CORE_RULESET
            | job_select::JOB_SELECT_SUPPORTED_CORE_RULESET
            | DESIGNATIONS_SUPPORTED_RULESET
            | extort::EXTORT_SUPPORTED_RULESET
            | meld::MELD_SUPPORTED_RULESET
            | LIVING_WEAPON_SUPPORTED_RULESET
            | LIVING_WEAPON_DEFAULT_RULESET
            | EMBALM_DEFAULT_CORE_RULESET
            | EMBALM_SUPPORTED_CORE_RULESET
            | HIDEAWAY_SUPPORTED_CORE_RULESET
            | INITIATIVE_SUPPORTED_RULESET
            | INITIATIVE_DEFAULT_RULESET
            | OFFSPRING_DEFAULT_CORE_RULESET
            | WARP_SUPPORTED_CORE_RULESET
            | BOLSTER_CORE_RULESET
            | BOLSTER_SUPPORTED_CORE_RULESET
            | DISCOVER_CORE_RULESET
            | DISCOVER_SUPPORTED_CORE_RULESET
            | BATCH_DEFAULT_CORE_RULESET
            | BATCH_SUPPORTED_CORE_RULESET
            | ASCEND_SUPPORTED_CORE_RULESET
            | BATCH_ANALYSIS_CORE_RULESET
            | POPULATE_CORE_RULESET
            | POPULATE_SUPPORTED_CORE_RULESET
            | UNIFIED_ATTACHED_EFFECTS_CORE_RULESET
            | UNIFIED_ATTACHED_EFFECTS_SUPPORTED_CORE_RULESET
            | UNIFIED_ATTACHED_EFFECTS_STABLE_CORE_RULESET
            | DUNGEON_DEPENDENCIES_CORE_RULESET
            | DUNGEON_DEPENDENCIES_DEFAULT_RULESET
            | VENTURE_DEFAULT_RULESET
            | MERGED_VENTURE_DEFAULT_RULESET
            | MERGED_DUNGEON_CORE_RULESET
            | ORACLE_GRAMMAR_CORE_RULESET
            | ORACLE_GRAMMAR_DEFAULT_CORE_RULESET
            | ORACLE_GRAMMAR_PUBLISHED_CORE_RULESET
            | MERGED_DUNGEON_SUPPORTED_CORE_RULESET
            | CURRENT_DUNGEON_SUPPORTED_CORE_RULESET
            | EXPLOIT_SUPPORTED_CORE_RULESET
            | ATTACHED_EFFECTS_CORE_RULESET
            | INTEGRATED_ANALYSIS_CORE_RULESET
            | INTEGRATED_DEFAULT_CORE_RULESET
            | INTEGRATED_SUPPORTED_CORE_RULESET
            | CLASS_MONSTROSITY_SUPPORTED_CORE_RULESET
            | INTEGRATED_CARD_FAMILIES_SUPPORTED_CORE_RULESET
            | COMBINED_MECHANICS_SUPPORTED_CORE_RULESET
            | RECONFIGURE_CORE_RULESET
            | reconfigure::RECONFIGURE_SUPPORTED_RULESET
            | mechanics::CORE
            | hand_discard::CORE
            | mechanics::SUPPORTED
            | mechanics::PRIOR_SUPPORTED
            | MIRACLE_CORE_RULESET
            | SOULBOND_CORE_RULESET
            | SOULBOND_SUPPORTED_CORE_RULESET
            | CLASH_CORE_RULESET
            | CLASH_SUPPORTED_CORE_RULESET
            | WATERBEND_SUPPORTED_CORE_RULESET
            | CURRENT_CORE_RULESET
            | PLOT_CORE_RULESET
            | PLOT_SUPPORTED_CORE_RULESET
            | INTEGRATED_CARD_FAMILIES_CORE_RULESET
            | COMBINED_MECHANICS_CORE_RULESET
            | PRE_STORM_CORE_RULESET
            | PROLIFERATE_CORE_RULESET
            | PRE_EQUIP_CORE_RULESET
            | CURRENT_SUPPORTED_PLAYTEST_CORE_RULESET
            | EXPANDED_SUPPORTED_PLAYTEST_CORE_RULESET
            | FIGHT_INVESTIGATE_SUPPORTED_CORE_RULESET
            | PROLIFERATE_SUPPORTED_CORE_RULESET
            | INTEGRATED_FOUNDATION_CORE_RULESET
            | AMASS_SUPPORTED_CORE_RULESET
            | CONNIVE_SUPPORTED_CORE_RULESET
            | MANIFEST_UNEARTH_DOMAIN_SUPPORTED_CORE_RULESET
            | PREPARED_SUPPORTED_CORE_RULESET
            | DISGUISE_SUPPORTED_CORE_RULESET
            | INTEGRATED_LEG_DECLARED_CORE_RULESET
            | PRE_LEG_BATCH_CORE_RULESET
            | PRE_ICE_FEM_CORE_RULESET
            | PRE_GENERALIZED_STAGED_PROCEDURES_CORE_RULESET
            | PRE_GENERIC_RELOCATION_CORE_RULESET
            | PRE_FEM_BATCH_CORE_RULESET
            | PRE_COMBINED_FEM_CORE_RULESET
            | PRE_COUNTER_PAYMENT_CORE_RULESET
            | COMBINED_CORE_RULESET
            | CURRENT_ARTIFACT_CORE_RULESET
            | CURRENT_TYPED_QUERY_CORE_RULESET
            | CONSOLIDATED_CORE_RULESET
            | PREVIOUS_DEFAULT_CORE_RULESET
            | INTEGRATED_PACK_CORE_RULESET
            | PRE_INTEGRATION_CORE_RULESET
            | EROSION_PACKET_CORE_RULESET
            | INSPECTION_PACKET_CORE_RULESET
            | MERGE_TARGET_CORE_RULESET
            | PACKET_CORE_RULESET
            | PREVIOUS_CORE_RULESET
            | EARLIER_DECLARED_CORE_RULESET
            | LEGACY_DECLARED_CORE_RULESET
            | FRANKENSTEIN_PREVIOUS_CORE_RULESET
            | FRANKENSTEIN_LEGACY_DECLARED_CORE_RULESET
    ) && !hand_discard::supports_stable_extension(pack)?
        && !attack_player::supports_stable_extension(pack)?
    {
        return Err(CombatAnalysisError::UnsupportedProfile);
    }
    let reachable: std::collections::BTreeSet<_> = definitions
        .iter()
        .flat_map(|id| pack.abilities(*id))
        .map(|ability| ability.mechanic)
        .collect();
    for descriptor in pack.ruleset().semantics() {
        let valid = if descriptor.namespace == SemanticNamespace::Mechanic {
            let mechanic = pack
                .catalog()
                .registries
                .mechanics
                .id_for(&descriptor.external_id)
                .ok_or(CombatAnalysisError::UnsupportedProfile)?;
            !reachable.contains(&mechanic) || valid_capabilities(pack, descriptor)
        } else {
            descriptor.required_capabilities.is_empty()
        };
        if descriptor.schema_version != 1
            || descriptor.content_hash
                != vizier_content_magic::semantic_descriptor_hash(
                    descriptor.namespace,
                    &descriptor.external_id,
                )
            || !valid
        {
            return Err(CombatAnalysisError::UnsupportedProfile);
        }
    }
    Ok(())
}

fn valid_capabilities(pack: &CardPack, descriptor: &SemanticDescriptor) -> bool {
    if descriptor.namespace != SemanticNamespace::Mechanic {
        return descriptor.required_capabilities.is_empty();
    }
    let Some(mechanic) = pack
        .catalog()
        .registries
        .mechanics
        .id_for(&descriptor.external_id)
    else {
        return false;
    };
    let abilities: Vec<_> = pack
        .catalog()
        .abilities
        .iter()
        .filter(|ability| ability.mechanic == mechanic)
        .collect();
    // Mechanic descriptors collect the primary program of every ability
    // sharing the mechanic, including static abilities outside the pool.
    // The pool gate independently checks the selected definitions.
    let mut required = std::collections::BTreeSet::new();
    for ability in &abilities {
        let programs = &ability.programs;
        let primary = programs
            .resolution
            .or(programs.replacement)
            .or_else(|| programs.continuous.first().copied());
        let Some(program) = primary.and_then(|id| pack.catalog().program(id)) else {
            return false;
        };
        required.extend(program.required_capabilities.iter().copied());
    }
    !abilities.is_empty() && descriptor.required_capabilities == required
}

// Reviewed additions leave the older combat inventory fingerprints intact.
// Per-definition validation still requires the registered capabilities.
const CORE_HASH_EXCLUDED_ACTIONS: &[vizier_rules::ActionKind] = &[
    vizier_rules::ActionKind::RemoveAllCountersFromObject,
    vizier_rules::ActionKind::CreateDamageEffect,
    vizier_rules::ActionKind::ChooseDamageSource,
    vizier_rules::ActionKind::CreateDepartureExileReplacement,
    vizier_rules::ActionKind::ElectEntryCost,
    vizier_rules::ActionKind::ElectEntryObjects,
    vizier_rules::ActionKind::OfferPlays,
    vizier_rules::ActionKind::AttachmentContinuousEffect,
    vizier_rules::ActionKind::EntryContinuousEffect,
    vizier_rules::ActionKind::AttachmentTapState,
    vizier_rules::ActionKind::WinIfArtifactNameGroupAtLeast,
    vizier_rules::ActionKind::TargetHandOptionalNonlandDiscardByChooser,
    vizier_rules::ActionKind::CreateTokenWithAttachmentCounters,
    vizier_rules::ActionKind::CreateTokensByChosenSubtype,
    vizier_rules::ActionKind::CreateTokensWithEntryCounters,
    vizier_rules::ActionKind::Airbend,
    vizier_rules::ActionKind::ConductBidding,
    vizier_rules::ActionKind::ConductVote,
    vizier_rules::ActionKind::ObjectSelection,
    vizier_rules::ActionKind::ShuffleGraveyard,
    vizier_rules::ActionKind::DiscoverWithResult,
    vizier_rules::ActionKind::ReplaceNextGameLoss,
    vizier_rules::ActionKind::RememberPlayer,
    vizier_rules::ActionKind::BatchSacrifice,
    vizier_rules::ActionKind::BindReanimatedAura,
    vizier_rules::ActionKind::InitializeDayAsEnters,
    vizier_rules::ActionKind::ReflexiveAttachedCreation,
    vizier_rules::ActionKind::Haunt,
    vizier_rules::ActionKind::Amplify,
    vizier_rules::ActionKind::CasualtyLoyaltyCopy,
    vizier_rules::ActionKind::CreationBatchWithDelayedEffect,
    vizier_rules::ActionKind::ShieldObjectFromChosenSource,
    vizier_rules::ActionKind::PreventChosenSourceDamageToTarget,
    vizier_rules::ActionKind::RedirectAttachedDamageToTarget,
    vizier_rules::ActionKind::DetachAttachedObject,
    vizier_rules::ActionKind::AttachObjects,
    vizier_rules::ActionKind::UnattachObjects,
    vizier_rules::ActionKind::CounterStackObjectTo,
    vizier_rules::ActionKind::GraveyardAttachmentChoice,
    vizier_rules::ActionKind::ReanimateTargetOnSourceHost,
    vizier_rules::ActionKind::AuraReturn,
    vizier_rules::ActionKind::InspectedLibraryCardToHand,
    vizier_rules::ActionKind::PlaceRandomMissingCounter,
    vizier_rules::ActionKind::RegisterTopExilePlayGrant,
    vizier_rules::ActionKind::SampleUncalledCoinsPerObject,
    vizier_rules::ActionKind::PublicLibraryPileChoice,
    vizier_rules::ActionKind::AdjustExistingCounters,
    vizier_rules::ActionKind::RemoveChosenCounters,
    vizier_rules::ActionKind::MoveChosenCounters,
    vizier_rules::ActionKind::RemoveChosenCountersOfKind,
    vizier_rules::ActionKind::MoveChosenCountersOfKind,
    vizier_rules::ActionKind::DistributeMovedCounters,
    vizier_rules::ActionKind::DistributeCopiedCounterKinds,
    vizier_rules::ActionKind::DistributeCountersAtResolution,
    vizier_rules::ActionKind::BoundedPlayerDraws,
    vizier_rules::ActionKind::RequireSourceAttackAtRandomOpponent,
    vizier_rules::ActionKind::SimultaneousSacrifice,
    vizier_rules::ActionKind::PlayersObjectSelection,
    vizier_rules::ActionKind::RingTemptation,
    vizier_rules::ActionKind::ExileResolvingSpell,
    vizier_rules::ActionKind::PutResolvingSpellOnLibraryBottom,
    vizier_rules::ActionKind::ShuffleResolvingSpellIntoLibrary,
    vizier_rules::ActionKind::ExileResolvingSpellWithCounters,
    vizier_rules::ActionKind::BecomeCopy,
    vizier_rules::ActionKind::RollDie,
    vizier_rules::ActionKind::RollKeepHighest,
    vizier_rules::ActionKind::RollDice,
    vizier_rules::ActionKind::FlipCoins,
    vizier_rules::ActionKind::FlipCalledCoins,
    vizier_rules::ActionKind::FlipUntilLoss,
    vizier_rules::ActionKind::MakeDayOrNight,
    vizier_rules::ActionKind::PlanarAction,
    vizier_rules::ActionKind::PlanarDeckCards,
    vizier_rules::ActionKind::RecordGivenGift,
    vizier_rules::ActionKind::OpenAttraction,
    vizier_rules::ActionKind::TakeAbilityAction,
    vizier_rules::ActionKind::DuplicateDepartedCounters,
    vizier_rules::ActionKind::GiveAnotherOfEachCounter,
    vizier_rules::ActionKind::ApplyObjectPowerDamageToSelf,
    vizier_rules::ActionKind::ApplySourceAmountDamageToTarget,
    vizier_rules::ActionKind::ApplySourceAmountDamageToController,
    vizier_rules::ActionKind::PlaceTargetAtLibraryBottom,
    vizier_rules::ActionKind::WinGame,
    vizier_rules::ActionKind::ExchangeControl,
    vizier_rules::ActionKind::PassControl,
    vizier_rules::ActionKind::EmblemCreation,
    vizier_rules::ActionKind::RecordSourceDirection,
    vizier_rules::ActionKind::ManageLinkedExileSet,
    vizier_rules::ActionKind::ManageMonarchExile,
    vizier_rules::ActionKind::ForbidDamagePreventionThisTurn,
    vizier_rules::ActionKind::ForbidOwnDamagePrevention,
    vizier_rules::ActionKind::CreateCopiesForEachOpponent,
    vizier_rules::ActionKind::RetargetStackObject,
    vizier_rules::ActionKind::CopyStackObjectForEach,
    vizier_rules::ActionKind::CopyResolvingSpell,
    vizier_rules::ActionKind::DemonstrateCopy,
    vizier_rules::ActionKind::EndTheTurn,
    vizier_rules::ActionKind::EndCombatPhase,
    vizier_rules::ActionKind::PhaseInCreatures,
    vizier_rules::ActionKind::AttachedEntry,
    vizier_rules::ActionKind::AttachedEntryAmongSet,
    vizier_rules::ActionKind::AttachAsTurnedFaceUp,
    vizier_rules::ActionKind::MoveResolvingSpell,
    vizier_rules::ActionKind::ConditionalEntry,
    vizier_rules::ActionKind::EntryExileCards,
    vizier_rules::ActionKind::EntryResult,
    vizier_rules::ActionKind::GrantEntryAbility,
    vizier_rules::ActionKind::SweepStackObjects,
    vizier_rules::ActionKind::RepeatProcessCapped,
    vizier_rules::ActionKind::ProcessStart,
    vizier_rules::ActionKind::ApplySourcePowerDamageToTarget,
    vizier_rules::ActionKind::ExchangeLifeTotals,
    vizier_rules::ActionKind::InspectObject,
    vizier_rules::ActionKind::PlaceTargetInLibraryFromTop,
    vizier_rules::ActionKind::SkipTurnPart,
    vizier_rules::ActionKind::ControlPlayerNextTurn,
    vizier_rules::ActionKind::ControlPlayerNextCombat,
    vizier_rules::ActionKind::AddTurnPhases,
    vizier_rules::ActionKind::GrantExtraTurns,
    vizier_rules::ActionKind::MillUntilAndReanimate,
    vizier_rules::ActionKind::GrantExtraTurnAfterNext,
    vizier_rules::ActionKind::ReturnCardTransformed,
    vizier_rules::ActionKind::PlotExiledCards,
    vizier_rules::ActionKind::ReduceSpeed,
    vizier_rules::ActionKind::CompleteManifestDread,
    vizier_rules::ActionKind::PhaseInObjects,
];

pub(super) fn core_hash(pack: &CardPack) -> Result<Hash256, CombatAnalysisError> {
    let ruleset = pack.ruleset();
    let mut builder = RulesetBuilder::new(ruleset.version());
    for capability in ruleset.capabilities() {
        if !matches!(capability, vizier_rules::Capability::CoreAction(kind)
            if CORE_HASH_EXCLUDED_ACTIONS.contains(kind))
        {
            builder.provide_capability(*capability);
        }
    }
    for (operation, signature) in ruleset.native_registry().iter() {
        builder
            .register_native(operation, signature.clone())
            .map_err(|_| CombatAnalysisError::UnsupportedProfile)?;
    }
    builder
        .freeze()
        .map(|ruleset| ruleset.hash())
        .map_err(|_| CombatAnalysisError::UnsupportedProfile)
}

/// Whether the pack holds a reviewed stable core and some of these reviewed
/// actions, and nothing else.
fn supports_stable_extension(
    pack: &CardPack,
    actions: &[vizier_rules::ActionKind],
) -> Result<bool, CombatAnalysisError> {
    use vizier_rules::Capability;
    let ruleset = pack.ruleset();
    let mut base = RulesetBuilder::new(ruleset.version());
    for &capability in ruleset.capabilities() {
        if matches!(
            capability,
            Capability::CoreAction(kind)
                if CORE_HASH_EXCLUDED_ACTIONS.contains(&kind) || actions.contains(&kind)
        ) {
            continue;
        }
        base.provide_capability(capability);
    }
    for (operation, signature) in ruleset.native_registry().iter() {
        base.register_native(operation, signature.clone())
            .map_err(|_| CombatAnalysisError::UnsupportedProfile)?;
    }
    base.freeze()
        .map(|base| {
            matches!(
                base.hash(),
                MERGED_DUNGEON_CORE_RULESET | ORACLE_GRAMMAR_CORE_RULESET
            )
        })
        .map_err(|_| CombatAnalysisError::UnsupportedProfile)
}

#[test]
fn analysis_core_ruleset_pin_matches_production_compiler() {
    artifact_name_group::assert_extension_profile();
    airbend::assert_extension_profile();
    hand_discard::check_artifact_profiles();
    attack_player::check_artifact_profiles();
    assert_fresh_analysis_profiles();

    let artifact = vizier_content_magic::content_parts::load_pack_with_reports(
        &vizier_content_magic::content_parts::supported_playtest_pack(),
    )
    .unwrap();
    let (supported, manifest, _) = CardPack::from_validated_artifact(artifact).unwrap();
    integrated::assert_published_combat_admission(&supported);
    assert_eq!(
        manifest.compiler_hash,
        vizier_content_magic_compiler::OracleGrammarSnapshot::compiler_hash()
    );
    assert_eq!(
        core_hash(&supported).unwrap(),
        ORACLE_GRAMMAR_PUBLISHED_CORE_RULESET
    );
    let licid = supported.id_for_name("Gliding Licid").unwrap();
    validate_declared(&supported, &[licid].into_iter().collect())
        .expect("the published Licid has reviewed native capabilities");
    let megamorph_definitions = [
        "979a581b-22a0-4461-8638-d219587323d7",
        "aa7a9689-e79a-4562-a621-eadc45966ce8",
        "05221ba6-53fd-4f45-b8b4-493724f75963",
        "43ace4d5-9006-4bad-bd17-3d368c20564d",
    ]
    .into_iter()
    .filter_map(|oracle| supported.id_for_oracle(oracle))
    .collect();
    validate_declared(&supported, &megamorph_definitions)
        .expect("supported megamorph definitions have reviewed native capabilities");
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/printed-combat.vzc"
    )))
    .unwrap();
    assert_eq!(CORE_RULESET, COMBINED_CORE_RULESET);
    assert_eq!(core_hash(&pack).unwrap(), ORACLE_GRAMMAR_CORE_RULESET);
}

#[cfg(test)]
fn assert_fresh_analysis_profiles() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis"
    ));
    for basename in ["printed-combat", "targeted-spells"] {
        // update-vertical-slice.sh --check verifies exact Grammar regeneration.
        let artifact = std::fs::read(root.join(format!("{basename}.vzc"))).unwrap();
        let fresh = CardPack::from_artifact(&artifact).unwrap();
        assert_eq!(
            core_hash(&fresh).unwrap(),
            ORACLE_GRAMMAR_CORE_RULESET,
            "{basename} uses the current stable base"
        );
        validate(&fresh).expect("fresh analysis artifact has a reviewed native profile");
    }
}
