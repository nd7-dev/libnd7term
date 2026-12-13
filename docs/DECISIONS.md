# Decisions

One entry per settled decision, newest last. Never edit an accepted entry;
supersede it with a new one and link both ways.

## Template

```
## ADR-NNNN: <short title>

- Date: YYYY-MM-DD
- Status: proposed | accepted | superseded by ADR-MMMM

### Context
What forced the decision. Facts, constraints, links.

### Decision
What we chose, in one or two sentences.

### Alternatives considered
Each with the reason it lost.

### Consequences
What becomes easier, what becomes harder, what we must revisit and when.
```

---

## ADR-0001: libnd7term lives in its own repository

- Date: 2026-12-12
- Status: accepted

### Context
`nd7-core` ADR-0009 proposed placing `libnd7term` at `crates/nd7term` inside
`nd7-core`'s Cargo workspace. The owner chose to develop `libnd7term` in a
separate repository, `~/code/nd7/libnd7term`, next to `nd7-core`.

### Decision
`libnd7term` lives in its own repository (`libnd7term`, Cargo package `nd7term`,
MIT licence). It never depends on `nd7-core`. `nd7-core` consumes it via a path
dependency (`../libnd7term`) during local development, and via a git dependency
once a remote repository exists.

### Alternatives considered
- **Workspace member inside `nd7-core`.** Lost because it couples release
  cadence and brings conformance harnesses, fuzz corpora, and terminal
  benchmarks into `nd7-core`.

### Consequences
- Cross-repo versions must be pinned explicitly between `nd7-core` and
  `libnd7term`.
- `libnd7term` maintains its own CI, decisions log, and spike reports.
- `nd7-core`'s documentation points here for `libnd7term`'s design.
- No remote exists yet: the repository is local until a GitHub remote is
  created.
