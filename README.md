# Nyades Atlas

A Windows desktop workspace for project knowledge, evidence, and agent coordination. Atlas renders Markdown files, explicit links and a single navigable canvas. The filesystem remains the source of truth.

- Pan and zoom the whole graph with the mouse; press **F** to fit, **/** to open the full note search.
- Press **Ctrl+F** to find text without obscuring the map. Matching cards show highlighted text, including a temporary excerpt for clipped descriptions or body-only results. In an open note, the same shortcut searches the visible text. **Enter** and **Shift+Enter** navigate, **Esc** clears the search and restores the original descriptions. These previews never change the Markdown files.
- Keep a blocker visible while tracking a workaround separately. Custom status labels and independent workaround markers are documented in the [vault format](docs/vault-format.md).
- Project notes in physical folders; stable canonical card IDs keep links intact when moving files.
- Distinct statuses for user requests, verified evidence, work, waiting and blocked. An obsolete blocker is dimmed only when a later, explicit same-project evidence card supersedes it.
- File activity and local Git history, including version inspection and non-overwriting restore.
- Attach images and static HTML mockups; open and copy card paths for collaboration.
- Background tray app; close the window to keep file watching.
- GPU-backed canvas rendering is enabled by default without removing graph cards. The Theme panel offers GPU and DOM compatibility modes; Atlas remembers the explicit choice locally and falls back to DOM if WebGL2 is unavailable or lost. GPU text and line rasterization can differ slightly from DOM; active cards and attachment previews retain their native presentation.
- Seven appearance presets (Dark, Light, Violet, Rose, Ocean, Forest, Custom), with neutral Dark as default. The title-bar Theme control includes Hue Shift for decorative accents and collection colors, independent reset, and saved preferences. Semantic states retain their own hue and contrast.

In the **?** management panel, turn on **Autostart** to start Atlas in the notification area when the current Windows user signs in. Turning it off removes only Atlas's own exact startup entry. Windows Startup Apps settings can independently disable startup; Atlas does not override them. The selected vault is retained in the launch arguments.

Hover a status in the legend to preview that status without filtering or moving the canvas.

![Atlas showing fictional projects](docs/images/overview.png)

![Hover preview of outstanding blockers](docs/images/status-preview.png)

![Light appearance with Hue Shift](docs/images/themes.png)

The public edition is local-first. Remote sync is off by default, even when the vault already has an origin. Explicitly enable an existing verified private GitHub HTTPS repository using the footer Git status or the sync command below. Atlas never creates the repository, rewrites its remote, forces a push, fetches or merges changes automatically. A dedicated root Secrets store is excluded from ordinary local history and remote sync. Previously tracked root secret paths remain intact and opaque; Atlas never automatically deletes them. If you explicitly choose to preserve a previously tracked encrypted KDBX sync, only that existing opaque file with verified format framing is eligible; Atlas never unlocks it, reads its secret records, or adds new secret paths. A prior encrypted-sync preference requires an explicit new decision before migration. Ordinary notes and assets can still contain sensitive data. Do not place credentials in ordinary notes; built-in checks are best-effort, not secret management. Local Git auto-commits use an explicit file allowlist when the vault itself is a Git root on main. Remote sync requires the explicit local preference, a verified private GitHub identity pinned by repository ID and an audited fast-forward, without a general backup or secret-management guarantee.

## Try a fictional example

Download the Windows x64 ZIP from [GitHub Releases](https://github.com/N1ades/nyades-atlas-desktop/releases), or build from source. Main-branch [Actions](https://github.com/N1ades/nyades-atlas-desktop/actions) artifacts are preview builds, not the stable update channel. Windows x64 requires Microsoft Edge WebView2 Runtime. Git is optional for local history. Use a trusted Git for Windows installation on PATH; keep the executable outside untrusted vault folders and enable auto-history only for a trusted, vault-owned Git root.

```powershell
python tools/create_demo.py --destination .\.local\demo
.\target\release\nyades-atlas.exe --check --vault .\.local\demo
.\target\release\nyades-atlas.exe --vault .\.local\demo
```

The example contains fabricated projects and observations. Never use a real private vault as a repository fixture or screenshot. Copy demo data to a separate folder before initializing Git for history; the app checks that the Git root is exactly that vault.

## Optional Git synchronization

The footer Git status opens a local settings modal. Confirm the existing repository and explicitly select whether the already-tracked encrypted file remains local or retains opaque ciphertext synchronization. Atlas uses the installed Git for Windows and GitHub CLI, with their existing authorization; it does not ask for, retrieve, or save credentials. Consent means automatic background push of permitted notes, attachments, and audited outgoing history; collaborators with access can read them. The secret check is best-effort. Existing remote history is not removed when disabling. An active operation must finish before a disable is applied. A changed origin, unknown repository visibility, divergent remote, excluded staged paths, or an unaudited outgoing path pauses sync and preserves local ordinary note history. Remote writes are pinned to the exact confirmed HTTPS URL and audited commit; fetch/tracking-ref changes remain manual Git operations. Git replacement objects, shallow/alternate object stores, active filters, reparse-path aliases and custom local transport configuration are unsupported. Historical Git data and the vault must be trusted. Extra tags and submodule refs are never automatically pushed. An opted-in existing ciphertext is checked for format framing only, not password/authenticated integrity; changes are evaluated on ordinary watched file events, startup or manual sync, not by monitoring the dedicated secret directory.

Read-only compatibility check (does not access remote or encrypted contents):
```powershell
.\nyades-atlas.exe --sync-compatibility --vault <vault-path>
```
Use the app settings or explicitly choose one of `local-only` / `preserve-existing-ciphertext`:
```powershell
.\nyades-atlas.exe --enable-existing-private-sync owner/repo --encrypted-store local-only --vault <vault-path>
.\nyades-atlas.exe --sync-now --vault <vault-path>
.\nyades-atlas.exe --disable-git-sync --vault <vault-path>
```

Do not silently replace an existing private edition. First review its previous encrypted-store and sync preferences, verify the existing private remote and obtain the owner's explicit choice. Preference metadata is stored outside the vault; neither the repo URL nor chosen mode is built into releases. No credential material belongs in the portable executable or ordinary notes.

## Portable updates

The public edition checks the latest published stable GitHub Release at startup and periodically while running. It only downloads the exact official Windows x64 executable from this repository after you choose **Install and restart** in the Updates panel. The release must contain a GitHub-provided SHA-256 digest matching both the downloaded size and bytes. The application uses Windows TLS trust; the repository owner and GitHub release integrity are the trust boundary, not a separately signed update channel.

Keep the portable file named `nyades-atlas.exe`, `Nyades Atlas.exe`, or `Nyades-Atlas-Windows-x64.exe` in a trusted, non-shared writable local folder inside your Windows user profile. Run Atlas without administrator elevation. Network drives, redirected folders outside the user profile, and broad write ACLs require manual updates. The updater stages the download next to the original, waits for Atlas work to finish, and verifies the original installation before atomically replacing only the executable. The selected vault is passed unchanged to the new version for read-only validation and reopening. A verified previous executable remains in the sibling update staging directory beside a durable update journal. The new UI must report successful graph and watcher startup before installation is accepted; the helper attempts to restore the previous executable and reports errors if any post-close step fails. If Windows or the computer stops in the middle of an update, quit Atlas, locate the stage with the matching journal and verify the SHA-256 of its previous.exe before restoring the original executable; never restore a mismatching file. The app does not update blindly or use an unrelated version registry.

This channel is for the public local-first edition only. It must not replace another edition or an independently customized build that contains features absent here. If updates cannot be installed automatically, acquire the matching edition from its trusted distribution and preserve your vault. The ZIP contains the app and the accompanying licensing notices.

## Build and test

Install Rust 1.98.1 (the CI-tested toolchain) with the Windows MSVC toolchain, Visual Studio C++ build tools, Node.js 22+, Python 3.11+ and Git. Tauri uses Windows WebView2.

```powershell
cargo test --locked
node --test tools/tests.cjs tools/file-event-dedupe.test.cjs tools/obsolete-blocker.test.cjs tools/theme.test.cjs tools/updater.test.cjs tools/sync.test.cjs tools/renderer.test.cjs tools/autostart.test.cjs tools/flexible-status.test.cjs tools/note-find.test.cjs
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

MIT, copyright 2026 Nyades / Nyades Lab. See [LICENSE](LICENSE). Dependencies retain their respective licenses. The Windows CI artifact and release ZIP include the MIT license and a generated third-party notice listing the exact locked dependency licenses, available notice texts, and source links.
