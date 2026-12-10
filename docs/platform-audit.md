# Windows and macOS compatibility audit

**Follow-up.** The timer no longer initiates Firefox installation, and the Mac release workflow now includes a real Firefox navigation test before artifact upload. Findings 1 and 2 below describe the original audit. The new test still needs a successful native Mac run to confirm the result.

Reviewed the local working tree on December 10, 2026, including uncommitted changes. Windows is the reference platform. The Mac implementation covers the core Firefox-based study session. The largest gaps are browser choice, consent to install Firefox, and verification of the actual user experience.

## Findings in priority order

1. **Starting a timer can install Firefox on Mac after the user dismisses setup.** The onboarding dialog offers a choice, but Start independently calls `launch()` on macOS. If Firefox is absent, that calls `install_study_browser()`, which runs the installer. The Windows path checks enabled components. On Mac, let the timer run by itself and put the download behind an explicit Install Firefox action. This is a source-confirmed path, not a download performed during this audit. See `src/bin/study-assistant.rs` in `Action::Start`, `launch` and `install_study_browser`, and `desktop/session.html` in `openWizard`.
2. **A Mac release passing its current tests can still have broken blocking.** The release script runs native Rust tests, launches the packaged dashboard and checks a policy reply from the native helper. The dashboard exits on its first Ready message, before normal settings initialization. The helper is exercised directly. Neither check launches Firefox, loads the extension or navigates to a blocked URL. The workflow runs manually or on version tags, so ordinary changes do not trigger it. See `macos/check-release.py`, `macos/build-release.sh`, `src/bin/study-assistant.rs` (smoke-test Ready handler) and `.github/workflows/desktop-release.yml`.
3. **The local Mac ZIP is unsuitable for acceptance testing.** The archive beside the checkout contains source, with no app executable. Its dashboard, extension background script, native platform code and build script differ from the working tree, even after normalizing line endings. The current release script produces separate Intel and Apple Silicon app ZIPs. It signs the binaries ad hoc and has no notarization step. A native development build and a downloaded public release need separate first-launch checks.
4. **The declared minimum Mac version needs qualification.** The bundle declares macOS 11.0, but setup, quit and completion call `showModal()` without a fallback. WebKit added support in Safari 15.4, which was an available update for Big Sur. An older system WebKit on an otherwise eligible Mac can therefore miss these dialogs. The extension also declares Firefox 140 or newer, while browser discovery accepts an installed Firefox executable without checking its version. Verify or explain both minimums during setup. See `macos/Info.plist`, `desktop/session.html`, `src/desktop/browser.rs`, `browser/gecko.json` and [WebKit’s Safari 15.4 release notes](https://webkit.org/blog/12445/new-webkit-features-in-safari-15-4/).

## Feature coverage

| Area | Windows baseline | Mac implementation and limits |
|---|---|---|
| Timer, completion, quit guard, theme and noise | Shared dashboard and session code. Timer-related logic covered in Rust tests. | Same core. Native quit handling exists. Dialog behavior, audio playback, sleep/wake and keyboard interaction need a Mac run. |
| Whole-site blocking in the usual browser | Session applies a local proxy configuration in usual-browser mode for browsers honoring Windows settings. Existing connections and cached pages can remain available. | No equivalent system integration. Starting a session cannot be relied on to block sites in Safari or personal Chrome. |
| Firefox study profile | Dedicated profile, extension setup, page exceptions, cleanup, tab memory, password-import guidance and profile reset. | Same feature paths plus Mac-specific Firefox discovery, installation and native-host registration. No signed XPI in the inspected tree. The launcher attempts to load the bundled extension temporarily. Reconnection after relaunch needs testing. |
| Chromium and optional browsers | Setup supports neither, either or both. Settings can enable or remove a browser from the Wizard and optionally erase its study data. Removing it leaves the browser installed. | Dashboard hides these controls. Startup chooses Firefox and the release ships only the Gecko extension. |
| App discovery and controls | Curated groups, installed-app discovery, WinGet classification and window minimization. | Looks up known bundle IDs, scans system and user Applications folders and supports manual selection. Minimizing windows needs Accessibility permission. Do not promise that selected apps cannot launch. |
| Install, uninstall and data | Path selection, shortcut options and per-user Control Panel uninstall. Preferences removal and browser-profile removal are separate. | ZIP containing an app to move to Applications. No equivalent uninstall wizard. Removing the bundle alone leaves the study data and user-level native-messaging manifest. |

## Evidence collected

- Ran `cargo test --locked` on Windows. 30 passed and one Edge test was ignored by default. Ran that test separately and it passed in real headless Edge with disposable profiles. It verified an allowed subdomain, a blocked subdomain and access after policy expiration using an explicit test proxy. It did not exercise the desktop's system-proxy switch.
- Ran the JavaScript site-policy suite (14 passed), Python catalog suite (4 passed) and Windows discovery fixture (passed).
- Ran `cargo check --locked --all-targets` for both `aarch64-apple-darwin` and `x86_64-apple-darwin` with the repository's metadata-only `DOCS_RS=1` path. Both passed. This skips the native Objective-C build and does not link or run an app.
- No native Mac runtime, packaged installation or uninstall was exercised in this audit. The Windows installer and system-proxy recovery tests are intended for a disposable account or runner and were not run against the developer's account.

## Smallest useful Mac release check

1. Build this exact revision on both Mac runners, retain the app ZIPs and record the revision. Open the downloaded app on a clean Mac account.
2. With Firefox absent, dismiss setup and start a timer. Verify that no download occurs once consent is fixed. Then explicitly install Firefox and confirm its study profile opens and reports filters ready.
3. Block a test host, allow one page, and verify both by navigating in Firefox. Test a cleanup rule, end the session and verify the temporary exception expires. Reopen Firefox and verify reconnection, saved tabs and persistence. Confirm personal Safari is unaffected.
4. Select a benign app with Accessibility denied, then grant permission and repeat with it already open. Verify minimization, pause and resume. Complete a short timer, play the noise, and exercise the quit and completion dialogs.
5. Remove the app, reinstall, and verify the documented behavior for settings, study cookies, native-host registration and the personal Firefox profile.
