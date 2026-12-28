# Repository Instructions

## PlayerView boundary exhaustiveness

PlayerView export, admission, decode and independent-root mappings over engine
enums must name every handled or rejected variant. Do not use `_ =>` or a
catch-all binding; enforce this in owned mapping modules with
`#![forbid(clippy::wildcard_enum_match_arm)]`. Keep unknown numeric wire-tag
refusal. New variants must force a recipient review on merge, and named
rejection still requires a foundation repair before admission. Exhaustiveness
does not replace the paired compliance and recipient-root proof in the
[card worker rules](design/agents/card-worker.md#playerview-admission-on-the-unified-base).

## Reading instructions

Read these before changing code or design.

- [Architecture](design/spec.md)
- [Code structure](design/code-structure.md)
- [Commit messages](design/commit-messages.md)
- [Current and parked work](design/work.md)

Keep `design/work.md` short. Put the active item first and link detailed designs
or trackers instead of copying their contents.

Vizier owns the engine, client and wire contracts, compliance corpus and
card tooling through verification on main. Browser play, hosted services,
collections and product publication belong to the service that pins a
Vizier commit. Do not add them here.
