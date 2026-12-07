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

What to read depends on why you are here.

**Card pipeline worker.** Your prompt names a job helper or a TASK and starts
with a line such as "Vizier card capability worker", "Vizier card packet
reviewer" or "Vizier staging integrator". That prompt is complete: do not read
the documents below first. Read only your role's page, and open a design
section when that page says your change needs it.

- Card editor or packet reviewer: [design/agents/card-worker.md](design/agents/card-worker.md)
- Staging integrator: [design/agents/integrator.md](design/agents/integrator.md)
- Repair supervisor: your operator context, then
  [design/card-repair-supervisor.md](design/card-repair-supervisor.md) and
  [commit messages](design/commit-messages.md)

**Everyone else.** Read these before changing code or design:

- [Architecture](design/spec.md)
- [Code structure](design/code-structure.md)
- [Commit messages](design/commit-messages.md)
- [Current and parked work](design/work.md)

Keep `design/work.md` short. Put the active item first and link detailed designs
or trackers instead of copying their contents.

Vizier is the engine, its client and wire contracts, the compliance corpus and
the card pipeline, which ends at vizier main. Browser play, the hosted Workers
other than the card coordinator, collections and product publication belong to
the hosted service, which pins a vizier commit. Do not add them here.
