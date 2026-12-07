# Commit Messages

Status: normative

Each commit should contain one coherent change. Its message should summarize
the behavior, capability, fix, or design that the commit adds.

## Format

- Write a required subject line of 50 characters or fewer when practical. The
  subject must not exceed 72 characters.
- Separate an optional body from the subject with one blank line.
- Wrap body text at 72 characters. Long URLs, commands, identifiers, and Git
  trailers may exceed that limit when splitting them would damage their value.
- Write the subject in imperative present tense, use sentence case, and omit a
  trailing period.

## Content

- Name the result of the change. Prefer `Add generational object IDs` over
  `Update object code`.
- Include the subsystem or rule area when the result would lack context.
- Use the body to explain motivation, constraints, compatibility effects, or
  tests when the subject cannot carry that information.
- Leave file inventories, step-by-step implementation notes, review chatter,
  and claims that the change does not prove out of the message.
- Split unrelated changes into separate commits with messages that describe
  each result.

Good subjects include:

```text
Add deterministic object arenas
Preserve zone-change provenance
Document data model migration
Fix replay after checkpoint restore
```

A commit that changes a public schema, replay contract, or stored format should
name the change in the subject and describe migration or compatibility behavior
in the body.
