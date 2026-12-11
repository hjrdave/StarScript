# Domain Docs

How the engineering skills should consume this repo's domain documentation when exploring the
codebase. This is a single-context repo.

## Before exploring, read these

- **`CONTEXT.md`** at the repo root: the glossary. Where a skill says `GLOSSARY.md`, read and
  update `CONTEXT.md` instead. Don't create a `GLOSSARY.md` or rename `CONTEXT.md`.
- **`docs/adr/`**: read ADRs that touch the area you're about to work in.

## File structure

```
/
├── CONTEXT.md
├── docs/adr/
│   ├── 0001-rust-stack-and-monorepo-layout.md
│   └── 0002-coastlines-are-polygons.md
├── crates/
└── apps/
```

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a
test name), use the term as defined in `CONTEXT.md`. Don't use the `_Avoid_` alternatives it
lists.

If the concept you need isn't in `CONTEXT.md` yet, that's a signal: either you're inventing
language the project doesn't use (reconsider) or there's a real gap (note it for
`/domain-modeling`).

## Flag ADR conflicts

If your output contradicts an existing ADR, surface it explicitly rather than silently overriding:

> _Contradicts ADR-0002 (coastlines are polygons), but worth reopening because…_
