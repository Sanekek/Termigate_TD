# Releasing Termigate TD

A tag builds both Linux architectures, universal macOS, and the browser archive from one commit. Publishing the resulting draft deploys its browser archive to Pages.

## One-time setup

- In GitHub **Settings → Pages → Build and deployment**, select **GitHub Actions**. In **Settings → Environments → github-pages**, allow deployments from tags matching `v*` if deployment restrictions are enabled.
- Use a maintainer account with permission to push the release commit to `main`, push tags, review Actions runs, publish releases, and read Pages settings. Run `gh auth login` and configure Git push credentials for `origin`. Publication from the GitHub UI or your authenticated local CLI triggers the Pages workflow.
- Install Rust using rustup (including rustfmt), Node.js 22.12+ and npm, Git, GitHub CLI, jq, Python 3, and unzip. On Linux, Playwright requires Chromium system libraries. From the checkout run:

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
scripts/release.sh v0.5
```

Use `v0.5` for Cargo version `0.5.0` or `v0.5.1` for a patch. The helper bumps Cargo.toml and Cargo.lock, checks formatting, runs the Rust tests, builds and smoke-tests native and browser packages, commits the version bump, and atomically pushes `main` and the tag. It watches the packaging run, checks all four draft assets, and prints the draft URL. The AUR recipe has its own source checksum and release cycle.

Review the generated notes and download the draft web asset. To play those exact files in a browser, run:

```sh
preview=$(mktemp -d)
gh release download v0.5 --pattern Termigate-TD-web.zip --dir "$preview"
unzip -q "$preview/Termigate-TD-web.zip" -d "$preview/Termigate_TD"
python3 -m http.server 8000 --bind 127.0.0.1 --directory "$preview"
```

Open `http://127.0.0.1:8000/Termigate_TD/`. The game loads its assets over static HTTP and saves progress in the browser for that origin. The native executable continues to use its normal save file.

## Publish and verify

Click **Publish release** in GitHub, or use the same checkout and run:

```sh
scripts/release.sh v0.5 --publish
```

You can also pass `--publish` on the first invocation to publish immediately after the asset checks. The Pages workflow downloads the web asset identified by the publication event and checks its SHA-256 digest before deployment. The helper watches the deployment, compares the hosted files with the release zip, and prints the Pages URL. When publishing in the UI, the Actions run links to the deployed site.

## Rehearsals and recovery

- For local browser development use `npm --prefix web run dev`. To build and check the production archive run `packaging/web-archive.sh`. The output is `target/dist/Termigate-TD-web.zip`.
- Run **Package Termigate TD → Run workflow** to rehearse all platform jobs. Tag pushes create drafts.
- If local checks fail before the version commit, inspect the changes. Restore the two generated version edits before fixing the failure and retrying from a clean checkout.
- After a push or a lost connection, repeat the same command at the tagged commit on `main`. The helper recognizes the existing tag and draft. For a failed CI job use `gh run rerun RUN_ID --failed` on the original run. After a packaging retry, review any replaced asset.
- For a Pages failure, fix the reported deployment configuration and rerun the failed Pages jobs. To deploy a published release manually, run **Deploy released browser game** with its tag; the workflow verifies the archive digest before deployment. If a released archive itself needs a fix, ship a new version.
