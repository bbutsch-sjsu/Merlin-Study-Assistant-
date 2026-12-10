# Academic Enhancement Wizard

Sessions can run from one minute to **720 hours (30 days)**. Choose minutes or hours beside Duration. During a session, **End session** and **Quit** both ask you to hover for a total of one minute. Moving away or switching windows pauses the countdown. Canceling resets it. Ending a session leaves the Wizard open. Quitting closes it. Developer mode starts off in the installed app and on in the developer build. Enabling it under **About → Developer options** adds an immediate action to each prompt. An existing preference is kept on update. The app closes immediately when the timer is idle.

## Install on Windows

[Download the latest Windows installer](https://github.com/bbutsch-sjsu/Merlin-Study-Assistant-/releases/latest/download/Academic-Enhancement-Wizard-Setup.exe). Run the EXE, choose an install folder and any optional browsers, then click **Finish** to open the app. No extraction or developer tools are needed. Developer mode starts off. Downloads from this private repository require an account with access.

## Developer setup

Clone the private repository after accepting your GitHub invitation. Both platforms use the same Cargo project. Rust source lives in `src/`, the dashboard in `desktop/`, and the browser extension in `browser/`.

| Platform | Prerequisites | Build from the repository root |
| --- | --- | --- |
| Windows x64 | Rust, the Edge WebView2 Evergreen Runtime, and binutils on PATH if using the GNU Rust toolchain | Run `.\install.ps1 -Developer` in PowerShell for the separate dev shortcut, dev settings and developer-mode default. |
| macOS | Stable Rust, Xcode Command Line Tools, and Python 3 | Run `bash macos/build-release.sh`. It builds, tests, and packages the app for the architecture of your shell. |

On Windows, open **Academic Enhancement Wizard** from the desktop. On macOS, extract the ZIP from `dist/` and move **Academic Enhancement Wizard.app** to Applications. Use **Settings** to set up Firefox, import passwords, and choose the appearance.

On the Session page, use the **Allowed pages** field to paste or drop addresses for the upcoming or running session. An exact page exception overrides its domain block in the connected study browser and expires when the session ends.

The [website policy review](catalog/web/README.md) includes the full domain catalog, proposed defaults, and the cleanup surfaces and study functions for each site.

## Get a packaged build

For a release, tag the tested commit with the Cargo version prefixed by `v`. The Windows job prepares a draft GitHub Release with the standalone EXE. The Mac packages are attached once their native checks pass. Review the assets and publish the draft.

For a test build, open **Actions → Desktop release → Run workflow** on the default branch, or push a version tag beginning with `v`. Open the completed run and choose the artifact for your machine. Each artifact contains one install ZIP.

| Artifact | Choose it for |
| --- | --- |
| `Study-Assistant-Windows-x64` | 64-bit Windows on Intel or AMD |
| `Study-Assistant-macOS-arm64` | Apple Silicon Macs |
| `Study-Assistant-macOS-x86_64` | Intel Macs |

### macOS

Extract the inner ZIP and move **Academic Enhancement Wizard.app** to Applications before launching it. The bundles are ad-hoc signed for development. Public distribution through Gatekeeper requires Developer ID signing and notarization.

Local and hosted macOS builds produce a ZIP only after Rust tests, bundle checks, a dashboard startup test, and a native messaging smoke test pass.

You can dismiss Firefox setup and use the timer alone. Starting a timer opens the study profile if Firefox is available. When Firefox is missing, only **Install Firefox** in the setup dialog starts a download.

Before uploading either Mac release, CI extracts the ZIP and tests the packaged app in a disposable Mac account. It dismisses setup with Firefox unavailable, then runs a separate session with real Firefox. The test observes a blocked lesson, grants that exact URL for one minute, checks a neighboring URL stays blocked, and revisits the lesson after the timer expires. Use the following command on a clean Mac test account with Node 22 and Firefox installed.

```sh
AEW_DISPOSABLE_MAC=1 node macos/session-e2e.mjs "/path/to/Academic Enhancement Wizard.app" "/Applications/Firefox.app/Contents/MacOS/firefox"
```

Study sessions use a dedicated Firefox profile. Previously used browser profiles are left on disk. Opening the profile registers the browser's native messaging manifest in your user Library. On first launch from Applications, Academic Enhancement Wizard creates its desktop shortcut if macOS permits Desktop access. Move the app to its final location before granting **System Settings → Privacy & Security → Accessibility** if you want it to minimize other applications. The timer and browser filters do not require that permission. App controls can look up installed applications by their Mac bundle identifiers. Windows-only catalog entries are skipped. Preferences and study profiles live under `~/Library/Application Support/Study Assistant`.

### Windows x64

Run the standalone installer from the release page. For the internal test ZIP, extract it and open **Academic Enhancement Wizard Setup.exe**. Click **Next**, choose an installation folder, select any optional study browsers, and click **Install**. On the final page, select a desktop shortcut, a Start menu entry, or an uninstall shortcut in the application folder, then click **Finish**. The app always appears in **Control Panel → Programs and Features** for the current account. Uninstall keeps your preferences unless you check the removal option. Study browser profiles and their saved data stay on disk.

To build the standalone EXE and its test ZIP locally, run `.\install.ps1 -PackageOnly`. It writes `dist/Academic-Enhancement-Wizard-Setup.exe` and `dist/Study-Assistant-Windows-x64.zip` without registering the browser connection or creating shortcuts.

## Study browser

The Firefox study profile starts with its own bookmarks, history and sign-ins. It can carry over appearance choices such as dark mode. The Firefox new-tab news feed and sponsored content are disabled. Bookmarks added in the study window stay in that profile. When a timer ends, open tabs stay in place for the next session.

Academic Enhancement Wizard reuses installed Firefox. On Windows, select it in Setup or use **Add Firefox** in Settings. The app downloads Mozilla’s build and verifies it before installation. Windows setup runs in the background for the current user and skips Firefox shortcuts. The Academic Enhancement Wizard desktop shortcut is the entry point. On macOS, Firefox is installed in the user's Applications folder.

In Settings, **Study profile → Open profile** opens the active dedicated browser’s data folder in Explorer or Finder. Firefox and Chromium use separate folders and saved tab lists. **My usual browser** uses the browser’s existing profile, so the Wizard has no separate profile to open.

Select **Remember open tabs for next session** below the study browser button to reopen the web addresses from that study profile the next time you launch it. The connected filter add-on saves the URLs in a separate local list for each study browser. Turning the checkbox off clears the saved lists. Private tabs, browser setup pages, and form contents are excluded.

In Firefox study-browser mode, Academic Enhancement Wizard offers to set up the study browser. It reuses Firefox when available and installs it when needed, then opens a dedicated study profile. If the package includes the Mozilla-signed `study-filters.xpi`, the app attempts to install it into that profile on browser launch. **Browser filters** reports readiness after the extension connects.

**Settings → Import passwords** opens instructions and the study profile. When Firefox is already running, use its menu to open Passwords. Choose **Import from a File** in the three-dot menu. Only Firefox handles the CSV. Delete the plaintext export after importing. Study defaults disable telemetry uploads and studies and keep Firefox’s standard tracking protection. Website permissions are maintained under **Browser filters**.

Open **Browser filters** to search the bundled social-site catalog and its reviewed additions. A row shows its effective permission. Use **Allow** or **Block** to override it. Pasting a full URL selects **Only this page**. Choose **Entire website** to include every path. **My rules** shows saved overrides, and **Reset** restores the inherited rule. YouTube and Reddit are allowed with cleanup enabled by default. YouTube, Reddit, and Discord each have their own switch under **Study session cleanup**. These switches change what is hidden on allowed pages. They do not override a website block. Unknown domains are allowed unless they match a parent rule.

During a session, the extension blocks configured website domains and their subdomains, including new tabs. The block page names the matching rule and shows the requested address. Under **I need this page for school**, a continuous 30-second hold allows that address for the rest of the timer. Different paths and query strings remain subject to the rule. Already-open blocked pages are covered in place and can open the review in another tab. Page cleanup can hide recommendations, Shorts and other selected elements on supported sites. Ending the session clears temporary exceptions and restores hidden content. Saved study-profile website rules still apply. Page cleanup depends on the site's current layout. Dark mode applies to the timer.

## Session breaks and audio

When the full timer expires, the app congratulates the student and suggests an outdoor break of roughly one minute per three minutes studied, rounded to a whole minute and capped at 30 minutes. The suggestion is optional. **Back to timer** dismisses it immediately.

Brown noise is off by default. Use **Settings → Noise blocker** before or during a session to enable playback and choose a volume. The app remembers both choices and stops playback when the session ends. The release includes an original, locally generated brown-noise MP3 for offline use. A personal `brown-noise.mp3` beside `settings.json` takes precedence over the bundled recording.

## App selection

**App controls → Your apps** lists recognized apps with their icons and categories. New apps are allowed by default. Click a row to switch between **Allowed** and **Blocked**, or use **Block suggested apps** to block detected games, launchers and Discord. Select **Messaging** or **Streaming** to view and apply another group. Scanning keeps existing choices. Check **Advanced apps** to show background tools, helpers and unrecognized Windows executables.

Opening App controls or starting your first session triggers local discovery once per launch. **Scan for apps** refreshes it. A refresh keeps explicit Allow and Block choices. Icons come from local executables or Mac application bundles and stay in memory. If an icon is unavailable, the row uses the app’s initial. The [registry documentation](catalog/apps/README.md) describes sources and coverage. Some portable apps require the file picker.

Choose **Add an app to block…** for a program the catalog missed. Select its Windows executable (`.exe`) or Mac application (`.app`). The app saves that path locally and marks it **Blocked**. Click the row to switch it to **Allowed**, or choose **Remove** to forget the path. If the program moves, choose its new location.

Starting or resuming app controls minimizes open windows of selected apps. Bringing one to the foreground or relaunching it minimizes its window again and leaves the process running. The connected study browser has its own exemption. **Pause app controls to save** lets you switch back to an app and edit or save a draft. **End session** releases controls. The timer stores preferences and selected executable paths under `%LOCALAPPDATA%\StudyAssistantPrototype\Desktop`. The app scan and browser connection run locally.

## Build and verify

Release Firefox requires a Mozilla-signed add-on for persistent installation. Zip the contents of the packaged `browser/gecko/` directory with `manifest.json` at the archive root. On macOS, find that directory inside the app bundle under `Contents/Resources`. Submit the ZIP for unlisted signing through Mozilla. [Mozilla’s signing instructions](https://extensionworkshop.com/documentation/publish/signing-and-distribution-overview/)

In development builds without a signed add-on, the desktop app loads its bundled temporary extension when opening the dedicated Firefox profile. Wait for the dashboard to report that website blocking is ready. Saved website rules apply even while the timer is idle. Temporary exceptions expire when the session ends.

Place the returned file at `browser/study-filters.xpi` in the source tree before packaging. Both desktop build scripts include the file when it is present. For the GitHub workflow, make the signed file available at that path in the checked-out revision.

`cargo test --release --locked` checks Rust behavior. `tests/scan_fixture.ps1` exercises app discovery against synthetic Windows records. On a Windows machine with Firefox installed, `py tests/desktop_smoke.py` launches a disposable dashboard and browser profile, exercises the connection, verifies a blocked site and an accessible notes page, and checks that the draft survives the end of the session.


The [desktop language assessment](docs/desktop-language.md) compares the current Rust core with C#/Avalonia and TypeScript/Electron.

On Windows, **Start session** applies the whole-site rules to browsers using Windows network settings. No DNS setup, browser extension, or administrator prompt is required. See [Website blocking on Windows](docs/windows-website-blocking.md) for coverage and recovery behavior.

On Windows, the Session screen offers **My usual browser**, **Firefox**, and **Chromium**. Setup lets you enable neither, either, or both study browsers. Fresh installs start with neither selected. Choosing an enabled browser opens its study profile and loads the bundled extension. In Settings, add a missing browser or remove it from the Wizard and choose whether to keep its study profile. Chromium setup uses WinGet’s verified per-user Hibbiki.Chromium package and requires Windows App Installer when Chromium is missing. No Chrome installation or personal Chrome profile is used.

### Windows developer launcher

Run `.\install.ps1 -Developer` from this checkout with the developer window closed to refresh the runnable build in `dist\developer`. Open **Academic Enhancement Wizard (Dev)** on the desktop. This build has its own settings and study profiles in `%LOCALAPPDATA%\StudyAssistantDeveloper\Desktop` and separate browser native-messaging registrations. Running or uninstalling the packaged installer leaves the developer launcher and data in place.
