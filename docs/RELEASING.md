# Publishing a Windows build

[Overview](../README.md) · [Versions and downloads](https://github.com/Jirkas-prog/laptop-power/releases)

## Before building

1. Keep the application ID, Windows Installer UpgradeCode and user data paths unchanged. Choose a new three-part version for a different binary. Update Cargo.toml, Cargo.lock, the numeric and text versions in build/app.rc and the package version in installer/. Check the in-app version and all download links in README.md.
2. Build from a clean checkout on Windows x64 using the project's build instructions. Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `.\build\release.ps1 -TestUI`. The script runs the Rust tests and a sample UI, verifies the packaged executable and writes the MSI and checksum into dist/.
3. On a disposable Windows account check installation, launch, language changes, upgrade, data retention and removal. Review both language variants and any hardware-dependent limitations. Inspect the extracted files for personal paths, debug data and credentials. Review the outgoing Git diff, images, dependency notices and history for secrets.
4. Use only sample data in screenshots. Keep the square PNG and JPEG preview in `store/laptop-power/` under 3 MiB each, at most 4096 pixels per side and ten megapixels. Give changed artwork a new URL or app version.

## Release and discovery

1. Tag the reviewed source as `vX.Y.Z`. Attach the versioned Windows x64 MSI, its SHA-256 sidecar and the third-party notices to the corresponding GitHub release. State the signing status and platform limitations. Keep past assets unchanged.
2. Download the assets without authentication. Verify each hash, the package version and the installer contents. Update the versioned links in the README and release notes together.
3. Publish the root `jirka-store.json` only after the release works. Keep the stable ID `laptop-power`, category `pc` and kind `link`. Set `installUrl` to the release page and `url` to the exact MSI. Use its lowercase SHA-256. Leave the portable EXE entry point unset. Keep the English and Czech fields on the same entry.
4. From a current [Jirka Store checkout](https://github.com/Jirkas-prog/jirka-store#how-the-live-github-index-works) run `dotnet run --project tools/Store.Index -c Release -- check ../laptop-power`, then `dotnet run --project tools/Store.Index -c Release -- live ../fresh-index` with a new output directory. Verify the app, platform, languages, checksum, release and both images. Compare the ID set against the previous live index.
5. Check the [profile](https://github.com/Jirkas-prog), desktop page, catalog, legacy page aliases, previews and download buttons. Verify branch and tag references, anonymous downloads and the UI on desktop and narrow screens.
