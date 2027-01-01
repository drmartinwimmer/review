# Lint Configurator Specification (`code-review-configure-lints`)

## 1. Purpose

`code-review-configure-lints` programmatically injects or removes curated Rust, Cargo, and Clippy lint configurations in `Cargo.toml` manifests so projects can adopt strict static hygiene with minimal manual setup.

## 2. Contract

- **Library & CLI Surface**: The authoritative public library and CLI surface is tracked in [API.md](API.md).
- **Profiles**: Supports `strict` (full safety, suppression, and maintainability presets) and `standard` profiles, as well as clean removal (`--remove`).
- **Workspace & Package Awareness**: Handles standalone packages, virtual workspaces, and root packages inside workspaces (configuring `[workspace.lints]` and `[lints] workspace = true` appropriately).

## 3. Invariants

1. **Format & Comment Preservation**: Edits `Cargo.toml` via format-preserving TOML manipulation so existing comments, whitespace, and unrelated tables remain intact.
2. **Idempotence**: Running injection twice on the same manifest produces no additional modifications; removing lints prunes empty lint tables cleanly without leaving stale sections.
3. **Validation Over Silent Corruption**: Rejects malformed manifests, missing `[workspace]`/`[package]` roots, or invalid lint table structures with typed errors rather than overwriting them.
4. **No Unbuffered Library Output**: Library functions return structured results without printing directly to stdout/stderr.
