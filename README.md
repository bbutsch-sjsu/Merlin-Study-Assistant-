# Study Assistant

## Work on the project

Clone the private repository after accepting your GitHub invitation. Both platforms use the same Cargo project. Rust source lives in `src/`, the dashboard in `desktop/`, and the browser extension in `browser/`.

| Platform | Prerequisites | Build from the repository root |
| --- | --- | --- |
| Windows x64 | Rust, the Edge WebView2 Evergreen Runtime, and binutils on PATH if using the GNU Rust toolchain | Run `.\install.ps1` in PowerShell. It builds the app, sets up native messaging for your account, and creates the desktop shortcut. |
| macOS | Stable Rust, Xcode Command Line Tools, and Python 3 | Run `bash macos/build-release.sh`. It builds, tests, and packages the app for the architecture of your shell. |

On Windows, open **Study Assistant - Rust Prototype** from the desktop. On macOS, extract the ZIP from `dist/` and move **Study Assistant.app** to Applications. Use **Settings** to choose the study browser and appearance.

On the Session page, expand **Temporary links** to paste or drop addresses for the upcoming or running session. An exact page exception overrides its domain block in the connected study browser and expires when the session ends.

The [website policy review](catalog/web/README.md) includes the full domain catalog, proposed defaults, and the cleanup surfaces and study functions for each site.

## Get a packaged build

In GitHub, open **Actions → Desktop release → Run workflow** on the default branch, or push a version tag beginning with `v`. Open the completed run and choose the artifact for your machine. Each artifact contains one install ZIP.

| Artifact | Choose it for |
| --- | --- |
| `Study-Assistant-Windows-x64` | 64-bit Windows on Intel or AMD |
| `Study-Assistant-macOS-arm64` | Apple Silicon Macs |
| `Study-Assistant-macOS-x86_64` | Intel Macs |

### macOS

Extract the inner ZIP and move **Study Assistant.app** to Applications before launching it. The bundles are ad-hoc signed for development. Public distribution through Gatekeeper requires Developer ID signing and notarization.

Local and hosted macOS builds produce a ZIP only after Rust tests, bundle checks, a dashboard startup test, and a native messaging smoke test pass.

A new installation uses Firefox for study. You can select another supported browser in Settings. Firefox, LibreWolf, Chrome, Edge and Brave use a separate study profile. Opening the profile registers the browser's native messaging manifest in your user Library. On first launch from Applications, Study Assistant creates its desktop shortcut if macOS permits Desktop access. Move the app to its final location before granting **System Settings → Privacy & Security → Accessibility** if you want it to minimize other applications. The timer and browser filters do not require that permission. App controls can look up installed applications by their Mac bundle identifiers. Windows-only catalog entries are skipped. Preferences and study profiles live under `~/Library/Application Support/Study Assistant`.

### Windows x64

Extract the inner ZIP to a permanent folder, right-click `setup-release.ps1`, and choose **Run with PowerShell**. Setup registers the browser connection and creates the desktop shortcut. The recipient needs the Edge WebView2 Evergreen Runtime and a supported browser.

To build the same ZIP locally, run `.\install.ps1 -PackageOnly`. It writes `dist/Study-Assistant-Windows-x64.zip` without registering the browser connection or creating shortcuts.

## Study browser

The Firefox study profile starts with its own bookmarks, history and sign-ins. It can carry over appearance choices such as dark mode. The Firefox new-tab news feed and sponsored content are disabled. Bookmarks added in the study window stay in that profile. When a timer ends, open tabs stay in place for the next session.

Study Assistant reuses installed Firefox. If it is missing, choose **Set up Firefox** on the Session page or **Install Firefox for study** in Settings. The app downloads Mozilla’s build and verifies it before installation. Windows setup runs in the background for the current user and skips Firefox shortcuts. The Study Assistant desktop shortcut is the entry point. On macOS, Firefox is installed in the user's Applications folder.

Select **Remember open tabs for next session** below the study browser button to reopen the web addresses from that study profile the next time you launch it. The connected filter add-on saves the URLs in a separate local list for each study browser. Turning the checkbox off clears the saved lists. Private tabs, browser setup pages, and form contents are excluded.

Firefox opens normally in its dedicated study profile. To enable website filters, open **Browser filters → Set up browser filters** in the dashboard. If the release includes `study-filters.xpi`, open **Add-ons and themes** in the Firefox study window, choose **Install Add-on From File** from the gear menu, and select the XPI at the path shown. The add-on stays installed across restarts. In development builds without a signed XPI, `about:debugging#/runtime/this-firefox` lets you load the displayed `gecko/manifest.json` as a temporary add-on. Repeat that only when testing filters after a Firefox restart.

LibreWolf loads its bundled temporary filter extension automatically at startup. Chrome, Edge and Brave show their extensions page for first-time setup. Enable Developer mode and load the folder shown under **Browser filters → Set up browser filters**. The dashboard confirms when the extension acknowledges the current settings.

Open **Settings → Website permissions** to search the bundled social-site catalog and its reviewed additions. A row shows its effective permission. Use **Allow** or **Block** to override it. Pasting a full URL selects **Exact page**. Choose **Whole site and subdomains** to include every path. **My rules** shows saved overrides, and **Reset** restores the inherited rule. YouTube and Reddit are allowed with cleanup enabled by default. Each has its own switch in Website permissions. Unknown domains are allowed unless they match a parent rule.

During a session, the extension blocks configured website domains and their subdomains, including new tabs. The block page names the matching rule and shows the requested address. Under **I need this page for school**, a continuous 30-second hold allows that address for the rest of the timer. Different paths and query strings remain subject to the rule. Already-open blocked pages are covered in place and can open the review in another tab. Page cleanup can hide recommendations, Shorts and other selected elements on supported sites. Ending the session releases the site rules and restores hidden content. Page cleanup depends on the site's current layout. Dark mode applies to the timer.

## Session breaks and audio

When the full timer expires, the app congratulates the student and suggests an outdoor break of roughly one minute per three minutes studied, rounded to a whole minute and capped at 30 minutes. The suggestion is optional. **Back to timer** dismisses it immediately.

Brown noise is off by default. Use **Settings → Brown noise** before or during a session to enable playback and choose a volume. The app remembers both choices and stops playback when the session ends. The release includes an original, locally generated brown-noise MP3 for offline use. A personal `brown-noise.mp3` beside `settings.json` takes precedence over the bundled recording.

## App selection

**App controls** shows a searchable catalog of browsers, messaging apps, media players, game launchers and productivity apps. The first time you open it after starting Study Assistant, a background check groups recognized apps under **Found on this device**. Check an app to minimize it during sessions. Turn off **Automatically find installed apps** to skip future automatic checks, or use **Refresh installed apps** at any time.

The Windows check reads local Start menu shortcuts, app registrations and installed-package records. The macOS check looks up known application bundles. Matches stay in memory until you quit. Study Assistant sends no app inventory to a server.

Choose **Add an app to minimize…** for a program the catalog missed. Select its Windows executable (`.exe`) or Mac application (`.app`). Study Assistant saves that path locally and selects it for minimization. Uncheck it to keep it available for later, or choose **Remove** to forget the path. If the program moves, choose its new location.

Starting or resuming app controls minimizes open windows of selected apps. Bringing one to the foreground or relaunching it minimizes its window again and leaves the process running. The connected study browser has its own exemption. **Pause app controls to save** lets you switch back to an app and edit or save a draft. **End session** releases controls. The timer stores preferences and selected executable paths under `%LOCALAPPDATA%\StudyAssistantPrototype\Desktop`. The app scan and browser connection run locally.

## Build and verify

Release Firefox requires a Mozilla-signed add-on for persistent installation. Zip the contents of the packaged `browser/gecko/` directory with `manifest.json` at the archive root. On macOS, find that directory inside the app bundle under `Contents/Resources`. Submit the ZIP for unlisted signing through Mozilla. [Mozilla’s signing instructions](https://extensionworkshop.com/documentation/publish/signing-and-distribution-overview/)

Place the returned file at `browser/study-filters.xpi` in the source tree before packaging. Both desktop build scripts include the file when it is present. For the GitHub workflow, make the signed file available at that path in the checked-out revision.

`cargo test --release --locked` checks Rust behavior. `tests/scan_fixture.ps1` exercises app discovery against synthetic Windows records. On the LibreWolf development machine, `py tests/desktop_smoke.py` launches a disposable dashboard and browser profile, exercises the connection, verifies a blocked site and an accessible notes page, and checks that the draft survives the end of the session.

