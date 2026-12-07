# Target filter contract repair

Status: active

This isolated repair extends the existing `PermanentCharacteristics` predicate
with `required_subtypes`: source subtype names become sorted, unique registry
IDs at compilation. Creature-target text can carry multiple required subtypes.
All required card types, subtypes and keywords must match
current characteristics together. Empty subtype requirements add no constraint.
Existing `PermanentSubtypes` keeps its unrestricted, any-listed-subtype meaning.
The creature-target parser no longer discards the creature requirement, and the
pump renderer no longer invents a creature requirement for a subtype-only target.

`query::target_matches_with_context` remains the targeting owner for selection
and resolution. Its permanent-characteristics evaluator consumes the new field;
text-word substitutions transform both required and excluded subtype lists.
`Any` includes playing players and current creature, planeswalker or battle
permanents. Cardpack admission resolves and caches these type IDs. Hidden cards,
spells, other permanents, stale object IDs and departed players are ineligible.
The shared runtime cardpack admission boundary rejects card faces and token
definitions with planeswalker or battle types until their rules exist. This
applies to source, compiled-catalog and artifact loading, including mixed-type
definitions; the currently admitted Any domain is therefore creatures and
players. The typed target predicate and its cached domain remain unchanged.

Prevention continues through the existing creation, matching and committed-event
reducer. Shields capture an object incarnation or player; no new persistent
state or evaluator is introduced. Source abilities retain their normal live/LKI
reference, copied and token abilities use the same typed definitions, and a new
object incarnation cannot inherit a captured target or shield. Replay uses the
unchanged event reducer under the pinned engine and cardpack.

Owner reservation: catalog section 188 becomes 189, manifest section 162 becomes
163. Outer artifact 85 and every operation/target tag remain unchanged. The
combined mainline baseline includes the separately reviewed IR 91,
continuation 1 and state codec 44 boundary; this targeting repair adds no
further IR, event or state version change.
Subtype requirements participate in source evidence and catalog hashes and in
the bounded artifact codec and validation. Recompile cardpacks; reject old
section versions, retain exact old engines for old histories, and provide no
upcaster or reinterpretation of old events.

The focused compiler and artifact tests cover typed lowering, verification,
Oracle rendering/recompilation, deterministic codec round trips, malformed IDs,
semantic hash distinctions and rejection of old section versions. Runtime tests
exercise actual target choices and resolution, type loss with subtype retention,
unrestricted Wall destruction, the admitted Any domain, shield depletion,
player departure, text substitutions retained in LKI, source departure, shield
incarnation boundaries and committed-event replay. Foundation matrices use local
objects and existing authoring operations; the subtype matrix uses canonical
activation sources because the local grammar has no subtype-pump expression.
The four retained canonical cases cover repeated paid pumps, combat power and
toughness, cleanup and creature/player shield depletion and expiry.

This packet does not establish executable planeswalker or battle behavior.
Admission tests reject their face and token characteristics; the prevention
matrix uses supported creatures and players and observes residual damage after
shield depletion. Current type-change operations use the existing four-kind
`PermanentType` vocabulary and cannot introduce either unsupported type. No
combat, loyalty or defense rules are added. Publication and the full production
gate remain coordinator work.

The reserved transitions are appended to `policy/version-migrations.json`;
baseline records remain intact. Publication must regenerate the vertical-slice,
Unlimited and supported fixtures for catalog 189 before independent validation.
The catalog-only characterization proof uses upstream's reviewed codec-44
baseline, not the retained codec-43 card-worker base. It continues to normalize
only the cardpack identity; it cannot approve a codec migration.
The assigned-card check recompiles the four consumer packs and evidence locally.
