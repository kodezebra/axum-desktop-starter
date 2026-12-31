# Release 0.0.27 checklist

- [x] Push `main` with merged triage/HPC/sheets work (`a06d928`)
- [x] Branch `feat/release-0.0.27`
- [x] Bump version 0.0.26 → 0.0.27 (`Cargo.toml`, `Cargo.lock`, `package.json`, `web/package.json`)
- [x] Verify: `bun run build`, `cargo test --workspace`, `cargo clippy --workspace -- -D warnings`
- [x] Commit bump on `feat/release-0.0.27`
- [x] Merge `--no-ff` to `main` and push
- [x] Tag `v0.0.27` and push tag
- [x] Confirm release workflow run and GitHub release assets (installer, portable zip, `SHA256SUMS.txt`)
