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

On first launch, choose an installed supported browser in Settings if your default is Safari. Firefox, LibreWolf, Chrome, Edge and Brave use a separate study profile. Opening the profile registers the browser's native messaging manifest in your user Library. Move the app to its final location before granting **System Settings → Privacy & Security → Accessibility** if you want it to minimize other applications. The timer and browser filters do not require that permission. App discovery looks up known Mac bundle identities after consent. Windows-only catalog entries are skipped. Preferences and study profiles live under `~/Library/Application Support/Study Assistant`.

### Windows x64

Extract the inner ZIP to a permanent folder, right-click `setup-release.ps1`, and choose **Run with PowerShell**. Setup registers the browser connection and creates the desktop shortcut. The recipient needs the Edge WebView2 Evergreen Runtime and a supported browser.

To build the same ZIP locally, run `.\install.ps1 -PackageOnly`. It writes `dist/Study-Assistant-Windows-x64.zip` without registering the browser connection or creating shortcuts.

## Study browser

The first launch copies supported toolbar preferences into the study profile. Firefox and LibreWolf can reuse toolbar placement, density and vertical-tab preferences. Chromium browsers can reuse bookmark-bar and Home-button visibility. Sign in to study sites separately in this profile. Tabs stay open when the timer ends.

If Firefox is missing, choose **Settings → Install Firefox for study**. On macOS, Study Assistant installs Mozilla’s Firefox in your user Applications folder. On Windows, follow the prompts in Mozilla’s Firefox installer when it opens. Study Assistant selects Firefox after setup. If Firefox is already installed, select it from the **Study browser** list.

Select **Remember open tabs for next session** below the study browser button to reopen the web addresses from that study profile the next time you launch it. Each study browser keeps a separate local list. Turning the checkbox off clears the saved lists. Private tabs, browser setup pages, and form contents are excluded.

Firefox and LibreWolf load the bundled temporary filter extension automatically at browser startup. A separate Rust helper connects to a loopback setup port within the new study profile, closes the listener, loads the extension and disconnects. Chrome, Edge and Brave show their extensions page for first-time setup. Enable Developer mode and load the folder shown under **Browser filters → Set up browser filters**. The dashboard confirms when the extension acknowledges the current settings.

During a session, the extension blocks configured website domains and their subdomains, including new tabs. The block page names the matching rule and shows the requested address. Under **I need this page for school**, a continuous 30-second hold allows that address for the rest of the timer. Different paths and query strings remain subject to the rule. Already-open blocked pages are covered in place and can open the review in another tab. Page cleanup can hide recommendations, Shorts and other selected elements on supported sites. Ending the session releases the site rules and restores hidden content. Page cleanup depends on the site's current layout. Dark mode applies to the timer.

## Session breaks and audio

When the full timer expires, the app congratulates the student and suggests an outdoor break of roughly one minute per three minutes studied, rounded to a whole minute and capped at 30 minutes. The suggestion is optional. **Back to timer** dismisses it immediately.

Brown noise is off by default. Use **Settings → Brown noise** before or during a session to enable playback and choose a volume. The app remembers both choices and stops playback when the session ends. The release includes an original, locally generated brown-noise MP3 for offline use. A personal `brown-noise.mp3` beside `settings.json` takes precedence over the bundled recording.

## App selection

Choose a built-in app or use **Find installed launchers and apps…** and **Allow scan**. The scanner matches registered executable paths and Start menu targets against the local catalog in `catalog/products.txt`. Each installed product appears once. Riot Client covers the VALORANT and League launcher entry points. Apply the choices to minimize matching foreground windows. Games launched directly can still run.

During a session, a selected app is minimized when brought to the foreground, including when reopened. The connected study browser has its own exemption. **Pause app controls to save** lets you switch back to an app and edit or save a draft. **End session** releases controls. The timer stores preferences and selected executable paths under `%LOCALAPPDATA%\StudyAssistantPrototype\Desktop`. The app scan and browser connection run locally.

## Build and verify

`cargo test --release --locked` checks Rust behavior. `tests/scan_fixture.ps1` exercises app discovery against synthetic Windows records. On the LibreWolf development machine, `py tests/desktop_smoke.py` launches a disposable dashboard and browser profile, exercises the connection, verifies a blocked site and an accessible notes page, and checks that the draft survives the end of the session.

