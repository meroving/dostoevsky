# Release checklist

PRD §10 M5 and NFR-7. Run top to bottom; every box must be checked before a public release.

## Each version, start to finish

Dostoevsky ships in these places from the same commit and the same version number:

| Channel | Built by | How writers update |
|---|---|---|
| GitHub Release (`.dmg`, Windows `.msi`) | `scripts/bundle.sh` for the `.dmg`, or the release workflow run by hand for both (`scripts/msi.sh`, on GitHub's Windows runner) | the app updates itself: downloads in the background, installs at Restart to Update or the next quit (1.0.x: its notice, then Download) |
| GitHub Release (Linux `.AppImage`, x86_64 and aarch64) | the release workflow (`UPDATES=1 scripts/appimage.sh`, on GitHub's Ubuntu 22.04 runners) | the AppImage updates itself where its folder is writable, from 1.3.1 (1.3.0's: download once more); AppImage managers update it from the `.zsync` beside it (from the release after 1.3.1) |
| Homebrew (`meroving/tap`) | `scripts/cask.sh` from that `.dmg` | the app updates itself (the cask says `auto_updates true`) |
| Mac App Store | the maintainers' sandboxed build, uploaded to App Store Connect | the App Store |

**Only the GitHub Release's files update themselves.** It's the `updates` cargo feature (TECH-NOTES §14), which
`scripts/bundle.sh` turns on for a build signed by the project's team (`UPDATES_TEAM`), so forks
don't ask dostoevsky.app; the `.msi` gets it from the release workflow (`UPDATES=1`), and a build
by hand has none. Both read the same `version.json`, which carries each file's checksum and a
signature by the release key (below), so a version goes out once its release has both files. The App Store build is made without it, so it has no update code at
all: App Review 2.4.5 forbids an app from updating itself or sending people elsewhere for new
versions. Its build fails if the update URL turns up in the binary.

1. **Version and commit.** Check the version's note in `crates/app/assets/whats-new/X.Y.Z/`
   (its README has the format; the folder is listed in `NOTES` in `whats_new.rs`): two to five short
   lines on what a writer will notice, one file per UI language.
   The first window shows it once after the update, and Help → What's New shows it again. A patch
   with nothing to say gets no note and shows none. To see it before the release, run a scripted
   build with `DOSTOEVSKY_VERSION=X.Y.Z DOSTOEVSKY_WHATS_NEW=1` and `last_seen_version` set to an
   older version in the support folder's `prefs.json`.
   Set `version` in `Cargo.toml`, run §1–§3, commit. The build number is
   the commit count plus the commits before the public history (`bundle.sh`), so it only grows if
   commits are added. Squashing `main` again keeps the count where it was: raise the base number in
   the bundle scripts first, or App Store Connect rejects the upload as a build it already has.
2. **App Store.** Build the sandboxed `.pkg` from that commit, upload it and submit it for review
   (release by hand, not on approval), then go on with step 3 without waiting: App Review takes days,
   and the other channels ship first. While the App Store has an older version, the landing page leads
   with the `.dmg` (`MAC_DOWNLOAD=dmg` in `internal/scripts/build_site.sh`). Once it's approved, release
   it in App Store Connect, set `MAC_DOWNLOAD` back to `store` and deploy the site again. If review
   rejects the build, fix it and resubmit.
3. **GitHub Release.** Tag `vX.Y.Z` on the same commit and push the tag, build the `.dmg` (§4), then
   `gh release create vX.Y.Z target/bundle/Dostoevsky-X.Y.Z.dmg --verify-tag --title "Dostoevsky X.Y.Z"`.
   Or run the release workflow on the tag (Actions → Release → Run workflow): it builds, signs,
   notarizes and drafts the release; look it over and publish. Either way the Windows `.msi`
   and the Linux AppImages come from the workflow: after a `.dmg` by hand, run it with *No .dmg*
   (`gh workflow run release.yml -f tag=vX.Y.Z -f no_dmg=true`), and it adds the `.msi` and both
   AppImages, each with its `.zsync`, to the release that's there. Until they're attached, AppImage
   managers asking for the latest release find no `.zsync`, so publish and run it close together.
   The `.msi` isn't signed yet, so Windows warns about an unknown publisher until there's a
   code-signing certificate.
4. **Homebrew.** Update the tap's cask (§5).
5. **The update, last.** Build and deploy the landing page (§5) on the Mac that holds the release
   key: `build_site.sh` downloads the release's `.dmg`, `.msi` and AppImages, signs them, and writes
   `version.json`, which is what updates every running copy within six hours. The release page must
   be public by then (What's New and Download open it).

## 1. Quality gates

- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `PROPTEST_CASES=50000 cargo test --release -p doc-model --test properties`
- [ ] `PROPTEST_CASES=20000 cargo test --release -p doc-format` (round trip, escaping, anchoring)
- [ ] `scripts/run_flows.sh` — all seven PRD §7 flows report `ok`; skim `target/flows/*.png`
- [ ] `scripts/e2e_bundle.sh` — every check `ok` or `known`; each `known` names an open bead
- [ ] `scripts/e2e_update.sh` — a real update installs at Restart and at Quit; another key's is refused
- [ ] Performance (NFR-1): `DOSTOEVSKY_PERF=1 cargo run --release -p dostoevsky <20k-word file>`;
      typing stays under 8 ms per keystroke (replace + layout), cycling likewise
- [ ] `cargo run --release -p doc-format --example bench_format`: 100k-word load < 300 ms

## 2. Data safety (NFR-2: zero data-loss bugs is a release gate)

- [ ] Plain `.md` files round-trip byte for byte (open, edit nothing, save → `cmp`)
- [ ] Kill the app (`kill -9`) with unsaved edits; relaunch restores them (FILE-4)
- [ ] Edit the file in another editor with and without local edits (FILE-5): silent reload,
      Keep mine / Load theirs / Compare; "Load theirs" puts ours in Backups
- [ ] Backups ring keeps 20 versions (Preferences → General → Show in Finder)

## 3. Manual pass

- [ ] VoiceOver: the page reads as text; a group announces "alternative 3 of 5, original: …";
      ghosted text announces "ghosted" (NFR-5)
- [ ] Reduce Motion on: explosion and stash flight become fades (Preferences shows it)
- [ ] IME: Japanese/Chinese input, accents (press and hold), emoji picker (⌃⌘Space), dictation
- [ ] keymap.json: add, override and `null`-remove a binding; a typo shows a toast
- [ ] Native tabs (Window → Merge All Windows), full screen (⌃⌘F)
- [ ] Open from Finder (Open With), drop a file on the Dock icon and on a window
- [ ] Dogfood gate (PRD §12): real writing ≥ 3×/week for 4 weeks with no data loss

## 4. Build, sign, notarize

`.github/workflows/release.yml` can do this on GitHub: run it by hand (Actions → Release → Run
workflow) with a pushed `vX.Y.Z` tag that matches `Cargo.toml`, and it builds, signs, notarizes and
attaches the `.dmg` to a draft release (its header lists the repository secrets it needs; pushing a
tag alone runs nothing). By hand:

One-time: a Developer ID Application certificate in the keychain, and either a notarytool
keychain profile

```sh
xcrun notarytool store-credentials dostoevsky-notary --apple-id <id> --team-id <TEAM> --password <app-specific>
SIGN_IDENTITY="Developer ID Application: <Name> (<TEAM>)" NOTARY_PROFILE=dostoevsky-notary scripts/bundle.sh
```

or an Apple API key. Put the key at `target/secrets/AuthKey_<KEY_ID>.p8` (`target/` is ignored), then:

```sh
SIGN_IDENTITY="Developer ID Application: <Name> (<TEAM>)" \
NOTARY_KEY_ID=<KEY_ID> NOTARY_ISSUER=<ISSUER_ID> scripts/bundle.sh
```

- [ ] `lipo -archs target/bundle/Dostoevsky.app/Contents/MacOS/dostoevsky` → `x86_64 arm64`
- [ ] `spctl --assess -vv target/bundle/Dostoevsky.app` → accepted, source=Notarized Developer ID
- [ ] Fresh macOS 13 VM: the .dmg opens without Gatekeeper warnings; app makes no network
      requests (Little Snitch or `nettop`, NFR-4) except the update check (dostoevsky.app, ~10 s
      after launch) and, when there's a newer version, its download from GitHub (TECH-NOTES §14)
- [ ] Tag `vX.Y.Z` and push it, then `gh release create` with the .dmg (or run the release
      workflow, which attaches it to a draft); release notes list format changes (there should be
      none), publish

## 5. After a release: the other channels

The `.dmg` on the GitHub Release is the file every other channel points at.

- [ ] **Homebrew.** The tap is [meroving/homebrew-tap](https://github.com/meroving/homebrew-tap),
      one file: `Casks/dostoevsky.rb`. `scripts/cask.sh --release vX.Y.Z` prints it with the new
      version and checksum (after a build by hand, `scripts/cask.sh target/bundle/Dostoevsky-X.Y.Z.dmg`
      does the same from the uploaded file). Homebrew only checks casks inside a tap, so write it
      into your local copy and check it there:

      ```sh
      brew tap meroving/tap && brew trust meroving/tap      # once
      scripts/cask.sh --release vX.Y.Z > "$(brew --repo meroving/tap)/Casks/dostoevsky.rb"
      brew style meroving/tap/dostoevsky && brew audit --cask --strict --online meroving/tap/dostoevsky
      git -C "$(brew --repo meroving/tap)" commit -am "dostoevsky X.Y.Z" && git -C "$(brew --repo meroving/tap)" push
      ```

      Writers install with `brew install meroving/tap/dostoevsky` (naming the tap in full trusts
      it) and update with `brew upgrade`. Once the repository meets Homebrew's notability rules,
      submit the cask to `homebrew/homebrew-cask` and retire the tap.
- [ ] **The update.** The landing page's build (`internal/scripts/build_site.sh`) writes
      `version.json` from the newest `v*` tag: it downloads that release's `.dmg`, `.msi` and AppImages, and the
      `sign` example (`crates/update/examples/sign.rs`) adds each one's size, SHA-256 and signature by
      the release key from the login Keychain. Its deploy publishes it, and every copy that updates
      itself installs it, so deploy only after the release is published and its files are final:
      replacing a file on the release afterwards breaks its checksum, and the apps refuse it until
      the site is built again.

### The release key

Updates are signed with an Ed25519 key (TECH-NOTES §14). Its public half is compiled into the app
(`crates/update/src/trust.rs`); the secret is in the maintainer's login Keychain as
`dostoevsky-update-signing`, and nowhere else but its offline backup. It never goes to CI.

- **Back it up** once, into a password manager:
  `security find-generic-password -s dostoevsky-update-signing -w`. Without it no new version can
  reach the apps that are out there except by a manual download.
- **On another Mac:** `security add-generic-password -s dostoevsky-update-signing -a ed25519 -w <hex>`.
- **If it leaks or is lost:** make a new one (`cargo run -p update --example keygen`, after deleting
  the old entry), add its public half to `RELEASE_KEYS` *beside* the old one and release; sign the
  releases after that with the new key, and drop the old one from `RELEASE_KEYS` a release later.
  With the old key lost, apps that know only it refuse the next release's file and show its
  *Download* line instead, which leads to the release page.
