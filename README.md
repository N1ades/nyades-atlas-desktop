# Nyades Atlas

A Windows desktop workspace for project knowledge, evidence, and agent coordination. Atlas renders Markdown files, explicit links and a single navigable canvas. The filesystem remains the source of truth.

- Pan and zoom the whole graph with the mouse; press **F** to fit, **/** to search.
- Project notes in physical folders; stable canonical card IDs keep links intact when moving files.
- Distinct statuses for user requests, verified evidence, work, waiting and blocked. An obsolete blocker is dimmed only when a later, explicit same-project evidence card supersedes it.
- File activity and local Git history, including version inspection and non-overwriting restore.
- Attach images and static HTML mockups; open and copy card paths for collaboration.
- Background tray app; close the window to keep file watching.
- Seven appearance presets (Dark, Light, Violet, Rose, Ocean, Forest, Custom), with neutral Dark as default. The title-bar Theme control includes Hue Shift for decorative accents and collection colors, independent reset, and saved preferences. Semantic states retain their own hue and contrast.

Hover a status in the legend to preview that status without filtering or moving the canvas.

![Atlas showing fictional projects](docs/images/overview.png)

![Hover preview of outstanding blockers](docs/images/status-preview.png)

![Light appearance with Hue Shift](docs/images/themes.png)

The public edition is local-first. It does not automatically push vaults to GitHub. A dedicated root Secrets store is outside the public app allowlist; ordinary notes and assets can still contain sensitive data. Do not place credentials in ordinary notes; built-in checks are best-effort, not secret management. Local Git auto-commits use an explicit file allowlist when the vault itself is a Git root on main. Remote publication and backup are separate, manual owner decisions.

## Try a fictional example

Download the Windows executable from a successful main-branch [Actions](https://github.com/N1ades/nyades-atlas-desktop/actions) workflow artifact, or build from source. Windows x64 requires Microsoft Edge WebView2 Runtime. Git is optional for local history. Use a trusted Git for Windows installation on PATH; keep the executable outside untrusted vault folders and enable auto-history only for a trusted, vault-owned Git root.

```powershell
python tools/create_demo.py --destination .\.local\demo
.\target\release\nyades-atlas.exe --check --vault .\.local\demo
.\target\release\nyades-atlas.exe --vault .\.local\demo
```

The example contains fabricated projects and observations. Never use a real private vault as a repository fixture or screenshot. Copy demo data to a separate folder before initializing Git for history; the app checks that the Git root is exactly that vault.

## Build and test

Install Rust 1.98.1 (the CI-tested toolchain) with the Windows MSVC toolchain, Visual Studio C++ build tools, Node.js 22+, Python 3.11+ and Git. Tauri uses Windows WebView2.

```powershell
cargo test --locked
node --test tools/tests.cjs tools/file-event-dedupe.test.cjs tools/obsolete-blocker.test.cjs tools/theme.test.cjs
python -m unittest discover -s tools -p "test_*.py"
cargo build --release --locked
```

## Maintain a vault

Read [the agent skill](skills/atlas-maintenance/SKILL.md) for the exact card and evidence protocol. See [the vault schema](docs/vault-format.md). After adding or moving Markdown cards:

```powershell
python tools/atlas.py --vault <vault-path> validate
python tools/atlas.py --vault <vault-path> build
```

For a new project layout: `python tools/project_layout.py --vault <vault-path> reflow`. To append a note to an existing reserved project group: `python tools/project_layout.py --vault <vault-path> append <canonical-id>`. Reflow is explicit and should not overwrite a deliberate manual arrangement.

## License

MIT, copyright 2026 Nyades / Nyades Lab. See [LICENSE](LICENSE). Dependencies retain their respective licenses. The Windows CI artifact includes the MIT license and a generated third-party notice listing the exact locked dependency licenses, available notice texts, and source links.
