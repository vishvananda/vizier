# Attached characteristic packet review

The four assigned Auras compile from Oracle text through typed static contributions.
Shared owners are `compiler_aura_characteristics`, `compiler_static_selected_characteristics`,
`static_program_selected_characteristics`, the catalog name-hash index, and the engine's
characteristic type, name and ability layers. SetCardName uses a new stable contribution
tag; selected type replacement reuses ChangeCardTypes. Existing native keyword clauses
retain their canonical compiler owner.

Native proof covers casting and resolution, multiple independent attachments, loss of
printed keywords and death triggers, activated and static abilities, preserved card types,
replaced names/colors/subtypes, removal/restoration, and earlier versus later static and
resolved keyword grants. Positive foundation cases use the `-characteristics`,
`-static-ability-loss` and `-later-*-survives` suffixes; negative cases use `-ability-loss`,
`-defender`, `-loses-flying` and `-earlier-*-removed`. Each support shard names exact IDs.
Rules-text reparsing preserves typed programs, and codec tests cover both contribution tags.

Recipient support is unverified on this pre-repin backend lane. The packet changes typed
characteristic representations and their derived public facts; native proof does not claim
PlayerView admission, serialized recipient round trips, independent recipient roots, or
issued action/payment continuation proof. The unified integration owner must verify both
recipients at initial state, cast/payment, attachment resolution and departure boundaries.
