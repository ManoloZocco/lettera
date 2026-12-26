# Releasing Lettera

End-to-end guide for cutting a signed, auto-updating release. Written for
somebody new to Tauri's release tooling — follow top to bottom once, then use
the "Cutting a release" checklist for subsequent versions.

---

## 1. One-time setup

### Signing key

The Tauri updater signs every bundle with a minisign keypair. Clients verify
the signature against the public key baked into `src-tauri/tauri.conf.json`.
**If you lose the private key or its password, users on old versions can't
upgrade.** Back both up into your password manager immediately.

| What                    | Where                                |
| ----------------------- | ------------------------------------ |
| Private key (encrypted) | `~/.tauri/lettera.key`               |
| Key password            | initially `~/.tauri/lettera-password.txt` |
| Public key              | `src-tauri/tauri.conf.json` → `plugins.updater.pubkey` |

After you've copied the password into a password manager, delete the plaintext
file:

```bash
rm ~/.tauri/lettera-password.txt
```

Keep `~/.tauri/lettera.key` around on your dev machine (it's only useful for
local signing tests) — CI gets its own copy via the GitHub secret below.

### GitHub secrets

In the repo → Settings → Secrets and variables → Actions, add:

| Name | Value |
| ---- | ----- |
| `TAURI_SIGNING_PRIVATE_KEY` | Full contents of `~/.tauri/lettera.key` (paste the output of `cat ~/.tauri/lettera.key`, including the `untrusted comment:` lines). |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The password for the private key. |

---

## 2. Cutting a release

Repeat this section for every new version.

1. **Bump the version** in both:
   - `src-tauri/tauri.conf.json` → top-level `version`
   - `package.json` → top-level `version`

2. **Write release notes** in `src/content/release-notes.ts`:
   - Add a new entry at the top.
   - Update the exported `CURRENT_VERSION` constant so the What's New dialog
     opens for existing users on first launch.

3. **Commit and tag:**

   ```bash
   git add -A
   git commit -m "chore: release v0.2.0"
   git tag v0.2.0
   git push origin main v0.2.0
   ```

4. **Watch the workflow.** Pushing a `v*` tag triggers
   `.github/workflows/release-tag.yml`, which runs
   `.github/workflows/release-build.yml`. It builds macOS (Apple Silicon and
   Intel), Windows and Linux, signs the bundles, and attaches them plus the
   updater manifest (`latest.json`) to the release (see section 6).
   The last job, `updater-manifest`, puts the plain download addresses in
   `latest.json` (`scripts/release/indirizzi.ts`), because `tauri-action` 1.x
   writes those of GitHub's API; it is red if a platform is missing there.
   Write the release notes on GitHub after the whole run: `tauri-action`
   empties them if a job is run again.

5. **Nothing to publish by hand.** The release goes public as soon as the
   first job uploads to it (`releaseDraft: false`). Tags containing `test`,
   `beta` or `dev` become prereleases, which the updater endpoint
   (`https://github.com/ManoloZocco/Lettera/releases/latest/download/latest.json`)
   does not serve.

6. **Verify from an installed app.** Install the previous version, hit
   Settings → About → Check for updates, confirm the upgrade flow completes
   and the app relaunches on the new version.

### macOS: ad-hoc signature and minimum version

`bundle.macOS` in `src-tauri/tauri.conf.json` sets two things on purpose:

- `signingIdentity: "-"` signs the whole `.app` ad hoc, with sealed
  resources. With only the linker's signature, macOS 15+ calls a browser
  download "damaged" and offers no way out but `xattr`; with the full ad-hoc
  seal it shows the usual block, which the user lifts once from System
  Settings › Privacy & Security › Open Anyway. The `.dmg` itself stays
  unsigned, and there is no notarization without a Developer ID.
- `hardenedRuntime: false` keeps the runtime behaviour of the earlier,
  unsigned builds. Hardened runtime without an entitlements file has not been
  tested (the updater's admin-install path is the likely casualty); turn it on
  together with a Developer ID and notarization.

The minimum macOS, 13.3, lives in `src-tauri/Info.plist`
(`LSMinimumSystemVersion`), which the bundler merges into the app's plist.
The WKWebView uses the system WebKit, which a Safari update does not replace,
and the frontend needs Safari 16.4 (regex lookbehind, Tailwind 4); below that
the editor is not expected to start (static analysis of the bundle, never
tried on a real Ventura or older), so macOS refuses to launch the app instead.
It is not `bundle.macOS.minimumSystemVersion` because that also becomes
`MACOSX_DEPLOYMENT_TARGET`, and with 13.3 the Xcode 27 linker writes
proc-macro dylibs that rustc cannot load ("can't find crate for
`zerofrom_derive`").

The download page (`docs/assets/app.js` on the `gh-pages` branch, `SIGNED_SINCE`)
shows the "Open Anyway" steps only from the first release signed this way.

### Quick installer (non-notarized builds)

The README offers this one-liner install command. It downloads
and runs the installer script that installs the app in `/Applications` and
removes `com.apple.quarantine`. It picks the Apple Silicon or the Intel DMG to
match the Mac; the `aarch64` in its name dates from when there was only one.

```bash
curl -fsSL https://github.com/ManoloZocco/Lettera/releases/latest/download/install-macos-aarch64.sh | bash
```

Useful variants:

```bash
# Install a specific tag instead of latest published release
curl -fsSL https://github.com/ManoloZocco/Lettera/releases/latest/download/install-macos-aarch64.sh | bash -s -- --tag v0.1.1
```

---

## 3. Beta / dev channels

The About pane channel selector is wired:

- `stable` uses the configured updater endpoint in `tauri.conf.json`
  (`/releases/latest/download/latest.json`).
- `beta` / `dev` resolve the most recent matching prerelease tag via GitHub
  Releases API, then install from
  `https://github.com/ManoloZocco/Lettera/releases/download/<tag>/latest.json`.
- Non-stable channel install is routed through
  `src-tauri/src/commands/updates.rs` because the JS updater API does not
  expose a runtime endpoint override.

Operational requirement: publish prerelease tags with suffixes `-beta.` or
`-dev.` (for example `v0.2.0-beta.1`, `v0.2.0-dev.1`). The resolver depends on
those tag markers.

---

## 4. One repo for code and releases

`ManoloZocco/Lettera` (public, GPL-3.0-or-later) holds the code and, since
0.2.65, the releases: installers, `latest.json`, the install script and the
`ambient-v1` sounds. The workflow publishes with the job's own `GITHUB_TOKEN`.
The download page, <https://manolozocco.github.io/lettera/>, is the `docs/`
folder of the `gh-pages` branch (worktree `../lettera-sito`, which
`scripts/sito/` writes to); pushing there does not start a release.

Copies installed up to 0.2.64 look for updates in the old
`ManoloZocco/lettera-releases` (`resolve_channel_endpoint` in
`src-tauri/src/commands/updates.rs` lists that repo's releases and takes the
newest stable one). 0.2.65 was also published there, once and by hand, with
only its `latest.json` and the install script: its download links point here,
and the version those copies install reads this repo from then on. While
lettera-releases stays public, copies that open late still find that bridge
(its Pages site is now only a redirect to manolozocco.github.io/lettera);
once it is private or gone they stay on their version until they are
reinstalled by hand.

---

## 5. Key rotation

If the signing key is ever compromised, or you migrate machines and want a
fresh one:

1. Generate a new keypair: `bun tauri signer generate -w ~/.tauri/lettera.key`
   (will prompt for a new password — store it immediately).
2. Ship one last update **with the old key** whose release notes warn users to
   re-download from GitHub on their next launch. The existing fleet will
   accept this update because it matches the current embedded pubkey.
3. Update `src-tauri/tauri.conf.json` → `plugins.updater.pubkey` with the new
   public key.
4. Update the `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets with the new values.
5. Cut the next release with the new key. Clients that took step 2's update
   will trust the new pubkey; clients that didn't will be stuck on whatever
   version they had — they'll need to re-download manually.

There is no way to "revoke" a pubkey remotely, so any user still running a
build with the old embedded pubkey could in theory be served a malicious
update signed by a leaked old key. This is why rotation is painful; do it only
if you have reason to believe the key leaked.

---

## 6. The build matrix

`release-build.yml` runs one job per system: macOS, Windows and Linux. The
macOS job is the primary one: only it uploads the install script and pushes
the version bump back to main. Its last step builds for Intel Macs,
cross-compiled on the Apple Silicon runner; the comments on that step and in
`src-tauri/.cargo/config.toml` say why it is built that way.

The download page (`docs/assets/app.js` on the `gh-pages` branch, `ASSETS`) and the
install script (`DMG_ARCH`) find each file by the end of its name: keep them
in step if a bundle name changes.
