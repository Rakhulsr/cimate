# Contributing

`main` only changes through pull requests. For anything beyond a small fix, open an issue first so the approach can be agreed on.

## Before opening a pull request

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same commands and checks that the code still compiles with Rust 1.88.

## What is expected

- One change per pull request, with a description of what it changes for the user.
- A bug fix comes with a test that fails without it, a new behavior with a test that covers it.
- The wallpaper is made only of ASCII glyphs, one color per cell, on a solid background.
- `main.rs` and `cli.rs` handle arguments and output. Everything else belongs in the library.
- Code for one terminal stays in its own module under `src/terminal/`.
- Comments state a constraint the code cannot show. They do not describe what the code does.
- Read and understand every line you submit, whatever tool wrote it.
- A new dependency needs a reason in the description.

## Releasing

For maintainers:

1. Change `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and merge both through a pull request.
2. Tag the merge commit on `main` and push the tag:

   ```
   git switch main && git pull
   git tag v0.2.0
   git push origin v0.2.0
   ```

The tag has to match `version`. GitHub Actions then builds the binaries and publishes the release with its installer.

The release workflow is generated. Change `dist-workspace.toml` and run `dist generate` instead of editing `.github/workflows/release.yml`.
