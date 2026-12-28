# Publishing Faultier

1. Set the workspace version in `Cargo.toml`, refresh `Cargo.lock` with `cargo check --workspace` and check the version with `cargo run --locked -- --version`.
2. Add `releases/vX.Y.Z.md` in the same pull request. The file name must match the workspace version. Check the names of all six archives in the release notes.
3. Wait for CI and the Release workflow. The pull request builds and tests all six packages. Download the `release-assets` artifact to inspect the archives and SHA256SUMS.
4. Squash merge into `main` when ready to publish. The commit adding the notes triggers a fresh build. Only the publish job has write access. It refuses to reuse a tag.
5. Check the tag against the merge commit. The workflow downloads the published files and compares their hashes. Extract the archive for your platform and run `faultier --version` and `faultier run examples/sunday.yaml --fast` from the extracted directory.

The release branch is `main`. Faultier ships on GitHub Releases. The workspace crates stay unpublished on crates.io.
