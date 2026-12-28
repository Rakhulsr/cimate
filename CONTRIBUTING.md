# Contributing

`main` is always ready to release and only changes through pull requests. For anything beyond a small fix, open an issue first so the approach can be agreed on.

## Branches and commits

1. Branch from `main`, named after the change: `feat/wezterm-support`, `fix/png-transparency`. Keep it short-lived.
2. Write [Conventional Commits](https://www.conventionalcommits.org): `<type>(<optional scope>): <description>`, with one of `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `chore`, `ci`. Keep the subject under 50 characters and use the body for why the change is needed.
3. Rebase onto `origin/main` before opening the pull request. Do not rebase once others work on the branch.
4. Link the issue in the description, for example `Closes #12`. Open a draft early if the change is complex.

Pull requests are merged with a merge commit, so every commit of the branch stays in the history.

## Before opening a pull request

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same commands, compiles with Rust 1.88 and checks the commit subjects.

## What is expected

- One logical change per pull request, below 400 changed lines where possible.
- A bug fix comes with a test that fails without it, a new behavior with a test that covers it.
- The wallpaper is made only of ASCII glyphs, one color per cell, on a solid background.
- `main.rs` and `cli.rs` handle arguments and output. Everything else belongs in the library.
- Code for one terminal stays in its own module under `src/terminal/`.
- Comments state a constraint the code cannot show. They do not describe what the code does.
- Read and understand every line you submit, whatever tool wrote it.
- A new dependency needs a reason in the description.

## Releasing

For maintainers. Versions follow [Semantic Versioning](https://semver.org).

1. Change `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and merge both through a pull request titled `chore: release 0.2.0`.
2. Tag the merge commit on `main` with the same version and push the tag:

   ```
   git switch main && git pull
   git tag -a v0.2.0 -m "Release 0.2.0"
   git push origin v0.2.0
   ```

GitHub Actions then builds the binaries and publishes the release with its installer.

`.github/workflows/release.yml` is edited by hand; `dist generate` leaves it alone. When `cargo-dist-version` changes, update the version in the workflow too.
