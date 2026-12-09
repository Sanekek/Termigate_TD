# Releasing Termigate TD

A tag builds both Linux architectures, universal macOS, and the browser archive from one commit. Publishing the resulting draft deploys its browser archive to Pages.

## One-time setup

- In GitHub **Settings → Pages → Build and deployment**, select **GitHub Actions**. In **Settings → Environments → github-pages**, allow deployments from tags matching `v*` if deployment restrictions are enabled.
- Use a maintainer account with permission to push the release commit to `main`, push tags, review Actions runs, publish releases, and read Pages settings. Run `gh auth login` and configure Git push credentials for `origin`. Publication from the GitHub UI or your authenticated local CLI triggers the Pages workflow.
- Install Rust using rustup (including rustfmt), Git, GitHub CLI, jq, Python 3, unzip, and `makepkg` (used to regenerate the AUR metadata). The release helper runs tests and package builds in CI by default, so Node.js, wasm-bindgen, and Playwright are only needed for local web development or `--verify-local`. To use the full local verification path, also install the optional web toolchain:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version "$(scripts/bindgen-version.sh)"
npm ci --prefix web
(cd web && npx playwright install --with-deps chromium)
```

You can set `CHROMIUM_PATH` to an installed Chromium executable. The release helper uses the browser bundled with Playwright by default.

## Make and review a draft

From a clean, up-to-date `main` checkout:

```sh
scripts/release.sh vMAJOR.MINOR
```

For example, `v0.6` becomes Cargo version `0.6.0`, and `v0.6.1` is a patch. Replace `MAJOR` and `MINOR` with the new release.

The helper edits only `Cargo.toml` (and the matching root entry in `Cargo.lock`), checks formatting, commits the version bump, and atomically pushes `main` and the tag. CI runs the tests and builds both Linux archives, universal macOS, and the browser zip. The helper watches that run, checks all four draft assets, downloads the tag tarball to compute its checksum, regenerates `packaging/aur/PKGBUILD` and `.SRCINFO`, commits `Update vMAJOR.MINOR release metadata`, and pushes `main` again. Use `--skip-aur` if `makepkg` is unavailable.

To run the same tests, release builds, native smoke test, and browser archive locally before pushing, add `--verify-local`. CI still verifies the tagged commit.

Review the generated notes and download the draft web asset. To play those exact files in a browser, run:

```sh
tag=vMAJOR.MINOR  # the tag you just released
preview=$(mktemp -d)
gh release download "$tag" --pattern Termigate-TD-web.zip --dir "$preview"
unzip -q "$preview/Termigate-TD-web.zip" -d "$preview/Termigate_TD"
python3 -m http.server 8000 --bind 127.0.0.1 --directory "$preview"
```

Open `http://127.0.0.1:8000/Termigate_TD/`. The game loads its assets over static HTTP and saves progress in the browser for that origin. The native executable continues to use its normal save file.

## Publish and verify

Click **Publish release** in GitHub, or use the same checkout and run:

```sh
scripts/release.sh vMAJOR.MINOR --publish
```

You can also pass `--publish` on the first invocation to publish immediately after the asset checks. The Pages workflow downloads the web asset identified by the publication event and checks its SHA-256 digest before deployment. The helper watches the deployment, compares the hosted files with the release zip, and prints the Pages URL. When publishing in the UI, the Actions run links to the deployed site.

## Rehearsals and recovery

- For local browser development use `npm --prefix web run dev`. That path uses a fast thin-LTO wasm build; `packaging/web-archive.sh` builds the production archive with the shipping release profile. The output is `target/dist/Termigate-TD-web.zip`.
- Run **Package Termigate TD → Run workflow** to rehearse all platform jobs without creating a tag. Tag pushes create drafts.
- If `--verify-local` fails before the version commit, inspect the changes. Restore the generated `Cargo.toml` and `Cargo.lock` edits, fix the failure, and retry from a clean checkout.
- After a push or a lost connection, repeat the same command at the tagged commit on `main`. The helper recognizes the existing tag and draft, and the AUR sync is idempotent. For a failed CI job use `gh run rerun RUN_ID --failed` on the original run. After a packaging retry, review any replaced asset.
- For a Pages failure, fix the reported deployment configuration and rerun the failed Pages jobs. To deploy a published release manually, run **Deploy released browser game** with its tag; the workflow verifies the archive digest before deployment. If a released archive itself needs a fix, ship a new version.
