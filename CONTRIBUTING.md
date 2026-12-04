# Contributing to meloet

## Setup and checks

How to set up a development PC and run meloet: [`docs/development/README.md`](docs/development/README.md) (for Ubuntu: [`docs/development/ubuntu.md`](docs/development/ubuntu.md); for Windows: [`docs/development/windows.md`](docs/development/windows.md)).

Run every check before you open a pull request:

```bash
scripts/check-all.sh
```

It runs formatting, the checks of the layers of `meloet-core` and of the screen code, clippy, the Rust tests, the type checks, the UI tests, the check that the product page holds none of the fake scenes (`ui/scenes/`, a page of their own) and the license check. The same command runs on GitHub Actions for every pull request.

## Branches and pull requests

- Never commit on `main`. Make a branch from `main`; its name starts with the kind of work:
  - `fea/…` adds a feature
  - `fix/…` fixes a feature
  - `doc/…` changes only documents
  - `refactor/…` refactoring
  - `chore/…` anything else
- Open a pull request to `main`. The check on GitHub Actions must pass.
- Only the owner merges.

## What does not belong in main

These may live on a work branch while the work goes on, but must be removed before the pull request is merged:

- working notes and progress logs (`docs/progress.md`, `docs/spec/open-questions.md`)
- bug reports written during a bug sweep (`docs/bugs/`)
- measurement logs and research notes
- screenshots taken for checking
- prototypes (`spikes/`)
- scratch scripts and one-off test programs
- listening notes
- documents an AI wrote for itself

`scripts/check-main-clean.sh` fails while any of `spikes/`, `docs/bugs/`, `docs/history/`, `docs/measurements/`, `docs/research/`, `docs/screenshots/`, `docs/progress.md` or `docs/spec/open-questions.md` is tracked; GitHub Actions runs it first.

What stays:

- product code and its tests
- the spec and the mocks (`docs/spec/`, `docs/design/`)
- `docs/architecture.md`, `docs/development/`, `docs/user/`
- the measuring tools (`tools/measure/`) and the development hooks
- `CLAUDE.md` and `.claude/`

## Licenses

The code is under MPL-2.0 (`LICENSE`). Do not bring in GPL or AGPL parts.
After adding a dependency, run `node licenses/check.mjs`.

## Writing

- Code comments and documents are in English.
- Words shown on the screen live in one place, `ui/src/text/`.
