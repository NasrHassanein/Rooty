<!--
Sync Impact Report
==================
Version change: 1.0.0 → 1.1.0
Bump rationale: MINOR — two new principles added (Reusability, Documentation) and existing
guidance materially expanded; no principle removed or redefined incompatibly.

Modified principles:
  - I. Code Quality → I. Code Quality (unchanged)
  - II. Simplicity → II. Simplicity (added reuse-before-build cross-reference)
  - III. Readability → III. Readability (unchanged)
  - (new) → IV. Reusability (absorbs the Rule of Three from Maintainability)
  - IV. Testing (NON-NEGOTIABLE) → V. Testing (NON-NEGOTIABLE) (renumbered; tests as
    usage documentation for shared components)
  - V. Maintainability → VI. Maintainability (renumbered; Rule of Three moved to IV,
    interface documentation moved to VII)
  - (new) → VII. Documentation

Added sections:
  - Principle IV. Reusability
  - Principle VII. Documentation

Modified sections:
  - Quality Standards: Documentation bullet now points to Principle VII
  - Development Workflow & Quality Gates: reuse check and docs gate added
  - Governance: scope statement (applies to all features and the whole codebase)

Removed sections: none

Dependent templates: not modified (they read this file at runtime).

Deferred TODOs:
  - Project name inferred from the repository directory ("rooty"); rename if the product
    name differs.
  - Language/tooling-specific commands (formatter, linter, test runner, doc generator) are
    intentionally unspecified until the technology stack is chosen in a feature plan.
-->

# Rooty Constitution

## Core Principles

### I. Code Quality

All code merged into the main branch MUST meet a consistent, automated quality bar.

- Code MUST pass the project's configured formatter and linter with zero errors; warnings
  MUST be fixed or explicitly suppressed with an inline justification.
- Errors MUST be handled explicitly: no silently swallowed exceptions, no ignored return
  codes, no catch-all handlers that hide failures.
- Inputs crossing a trust boundary (user input, network, files, environment) MUST be
  validated at that boundary.
- No dead code, commented-out code, or unused dependencies may be committed.
- Secrets and credentials MUST NOT be committed to the repository.

**Rationale**: Automated, uniform standards remove style debates from review and catch whole
classes of defects before they ship.

### II. Simplicity

The simplest solution that satisfies the current, specified requirements MUST be chosen.

- YAGNI: features, configuration options, and extension points MUST NOT be added for
  hypothetical future needs.
- Before writing new code, existing project modules and the standard library MUST be checked
  for something that already solves the problem (see Principle IV).
- New abstractions (interfaces, base classes, layers, frameworks) MUST have at least two
  concrete uses or a documented, present-day reason to exist.
- New third-party dependencies MUST be justified in the plan or PR description (what it
  replaces, why writing it in-house is worse).
- Any deviation that adds complexity MUST be recorded in the plan's Complexity Tracking
  section with the simpler alternative that was rejected and why.

**Rationale**: Complexity is the main driver of defects and slow change; every unit of it must
earn its place.

### III. Readability

Code is written for the next reader first and the compiler second.

- Names MUST describe intent (what and why), not mechanics; abbreviations are allowed only
  when they are standard in the domain.
- Functions SHOULD do one thing and stay short enough to understand without scrolling;
  deep nesting (more than 3 levels) MUST be refactored or justified.
- Comments MUST explain *why* (constraints, trade-offs, non-obvious decisions), not restate
  *what* the code does.
- Each module MUST have a single, clearly stated responsibility.
- Consistency with existing project conventions takes precedence over personal preference.

**Rationale**: Code is read far more often than it is written; readable code is cheaper to
review, debug, and change.

### IV. Reusability

Shared logic MUST live in one place and be built to be used from many.

- Duplicated logic MUST be extracted into a shared component once a third occurrence
  appears (Rule of Three); copy-paste of non-trivial logic across features is not permitted
  without a justification in review.
- Reusable components MUST be small, focused, and free of feature-specific assumptions;
  they receive what they need through parameters or interfaces, not hidden global state.
- Side effects (I/O, network, persistence, time, randomness) MUST be kept at the edges so
  that core logic is pure and reusable in any context, including tests.
- Shared components MUST have a stable, documented public interface (see Principle VII)
  and their own tests (see Principle V).
- Reuse MUST NOT override Simplicity: do not generalize code before there is a real second
  consumer.

**Rationale**: A single well-tested implementation is fixed once and improves everywhere;
duplication multiplies bugs and divergent behavior.

### V. Testing (NON-NEGOTIABLE)

Every behavior change MUST be accompanied by automated tests that prove it.

- Tests MUST be written before or alongside the implementation, and a new test MUST be
  observed failing before the code that makes it pass is written (Red-Green-Refactor).
- Every bug fix MUST include a regression test that reproduces the bug.
- Unit tests MUST be fast, deterministic, and independent of execution order, network, and
  wall-clock time.
- Integration tests MUST cover interactions between components and with external systems
  (APIs, databases, file formats) at their contracts.
- Shared/reusable components MUST have tests that also serve as usage examples.
- The full test suite MUST pass before merge; flaky tests MUST be fixed or quarantined with
  a tracked issue, never ignored.
- Coverage of changed code SHOULD be at least 80%; coverage is a signal, not a target, and
  MUST NOT be gamed with assertion-free tests.

**Rationale**: Tests are the executable specification and the safety net that makes refactoring
and simplification possible.

### VI. Maintainability

The codebase MUST stay easy to change over its whole lifetime.

- Modules MUST have low coupling and high cohesion; dependencies MUST point from
  higher-level policy to lower-level detail through clear interfaces.
- Breaking changes to public interfaces MUST be versioned and documented with a migration
  note.
- Each change SHOULD leave touched code at least as clean as it was found; known technical
  debt MUST be recorded as a tracked issue rather than left as silent TODOs.
- Project structure MUST be predictable: related code lives together, and the same kind of
  thing is always found in the same kind of place.

**Rationale**: Most of a system's cost is in its maintenance; structure and documentation
decide whether that cost stays linear or grows exponentially.

### VII. Documentation

Documentation is part of the deliverable, not an afterthought, for every feature and for the
codebase as a whole.

- The repository MUST contain a README describing purpose, setup, how to run, how to test,
  and where to find further docs.
- Every feature MUST have its spec and plan kept in `specs/`; when implementation diverges
  from them, they MUST be updated in the same change.
- Every public interface (module, function, class, API endpoint, CLI command, config option)
  MUST document its purpose, inputs, outputs, errors, and an example where non-obvious.
- Significant architectural decisions MUST be recorded (e.g., an ADR) with context, options
  considered, and the reason for the choice.
- Documentation MUST be updated in the same change as the behavior it describes; outdated
  docs are treated as defects.
- User-visible changes MUST be noted in a changelog.

**Rationale**: Undocumented code can only be maintained by its author; documentation makes
knowledge shareable, onboarding fast, and reuse possible.

## Quality Standards

- **Automation**: Formatting, linting, and the full test suite MUST run in CI on every
  change; a red build blocks merge.
- **Documentation**: Requirements are defined in Principle VII; where tooling allows, doc
  generation and link checks SHOULD run in CI.
- **Dependencies**: Dependencies MUST be pinned to explicit versions and reviewed for
  maintenance status and license before adoption.
- **Size limits**: Files exceeding ~400 lines or functions exceeding ~50 lines SHOULD be
  split; exceeding them requires a justification in review.

## Development Workflow & Quality Gates

1. Every feature starts with a specification (`/speckit-specify`) and an implementation plan
   (`/speckit-plan`); the plan's Constitution Check MUST pass before implementation starts.
2. The plan MUST identify existing components to reuse and any new shared components to
   create.
3. Work proceeds in small, focused, reviewable changes; each change SHOULD address one
   concern.
4. Every change MUST be reviewed by at least one person (or an agreed reviewer agent plus a
   human owner) who verifies compliance with these principles.
5. Merge gates: CI green (format, lint, tests), review approved, documentation updated
   (README, interface docs, spec/plan, changelog as applicable), complexity deviations
   justified.
6. Refactoring MUST NOT change behavior and MUST be done under a passing test suite, in
   changes separate from feature work where practical.

## Governance

- This constitution applies to all features and the entire codebase, including existing
  code when it is modified.
- This constitution supersedes all other development practices and conventions in this
  project. Where a conflict exists, this document wins.
- **Amendments** require a written proposal describing the change and its rationale, review
  and approval by the project maintainers, and a migration plan for any existing code that
  becomes non-compliant.
- **Versioning** follows semantic versioning:
  - MAJOR: removal or backward-incompatible redefinition of a principle or governance rule.
  - MINOR: a new principle or section, or materially expanded guidance.
  - PATCH: clarifications, wording, and typo fixes with no semantic change.
- **Compliance review**: Every plan's Constitution Check and every code review MUST verify
  compliance. Any accepted violation MUST be documented with its justification in the plan's
  Complexity Tracking section. Compliance with the constitution SHOULD be reviewed at least
  once per release cycle.

**Version**: 1.1.0 | **Ratified**: 2026-12-11 | **Last Amended**: 2026-12-11
