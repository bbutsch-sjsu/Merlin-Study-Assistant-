# Study Assistant

Open **Study Assistant - Rust Prototype** on the desktop. **Start session** opens a dedicated study profile in the default Windows browser. The standalone Rust timer has dark, light and system appearance options.

## macOS release

In GitHub Actions, run **macOS release** from the default branch, or push a version tag beginning with `v`. Two native runners build and test the same Rust sources. Each successful job uploads an artifact containing a release zip. Choose **arm64** for an Apple Silicon Mac or **x86_64** for an Intel Mac. Extract the inner zip and move **Study Assistant.app** to Applications before launching it. The bundles are ad-hoc signed for development. Public distribution through Gatekeeper requires Developer ID signing and notarization.

To build locally on a Mac with current stable Rust, Xcode Command Line Tools and Python 3, run `bash macos/build-release.sh`. The zip is written to `dist/` only after Rust tests, bundle checks, a dashboard startup test and a native messaging smoke test pass. The script builds for the architecture of the current shell.

On first launch, choose an installed supported browser in Settings if your default is Safari. Firefox, LibreWolf, Chrome, Edge and Brave use a separate study profile. Opening the profile registers the browser's native messaging manifest in your user Library. Move the app to its final location before granting **System Settings → Privacy & Security → Accessibility** if you want it to minimize other applications. The timer and browser filters do not require that permission. App discovery looks up known Mac bundle identities after consent. Windows-only catalog entries are skipped. Preferences and study profiles live under `~/Library/Application Support/Study Assistant`.

## Run the Windows x64 release

Extract the entire 7-Zip archive to a permanent folder on your PC. Right-click `setup-release.ps1` in that folder and choose **Run with PowerShell**. Setup registers the browser connection for your Windows account and creates the **Study Assistant - Rust Prototype** desktop shortcut. Launch it from that shortcut. Keep the extracted folder in place. Requires the Microsoft Edge WebView2 Evergreen Runtime and a supported browser. Rust is only needed to build from source.

## Study browser

The first launch copies supported toolbar preferences into the study profile. Firefox and LibreWolf can reuse toolbar placement, density and vertical-tab preferences. Chromium browsers can reuse bookmark-bar and Home-button visibility. Sign in to study sites separately in this profile. Tabs stay open when the timer ends.

Firefox and LibreWolf load the bundled temporary filter extension automatically at browser startup. A separate Rust helper connects to a loopback setup port within the new study profile, closes the listener, loads the extension and disconnects. Chrome, Edge and Brave show their extensions page for first-time setup. Enable Developer mode and load the folder shown in the timer. The dashboard confirms when the extension acknowledges the current settings.

During a session, the extension blocks configured website domains and their subdomains, including new tabs. Already-open blocked pages are covered in place. Page cleanup can hide recommendations, Shorts and other selected elements on supported sites. Ending the session releases the site rules and restores hidden content. Page cleanup depends on the site's current layout. Dark mode applies to the timer.

## App selection

Choose a built-in app or use **Find installed launchers and apps…** and **Allow scan**. The scanner matches registered executable paths and Start menu targets against the local catalog in `catalog/products.txt`. Each installed product appears once. Riot Client covers the VALORANT and League launcher entry points. Apply the choices to minimize matching foreground windows. Games launched directly can still run.

During a session, a selected app is minimized when brought to the foreground, including when reopened. The connected study browser has its own exemption. **Pause app controls to save** lets you switch back to an app and edit or save a draft. **End session** releases controls. The timer stores preferences and selected executable paths under `%LOCALAPPDATA%\StudyAssistantPrototype\Desktop`. The app scan and browser connection run locally.

## Build and verify

Run `.\install.ps1` in PowerShell on Windows x64 with Rust and the Evergreen WebView2 runtime. WebView2 renders the timer dashboard. The installer builds the executables, registers current-user native-messaging hosts and updates the desktop shortcut. The GNU Rust toolchain requires binutils on PATH.

`cargo test --release --locked` checks Rust behavior. `tests/scan_fixture.ps1` exercises app discovery against synthetic Windows records. On the LibreWolf development machine, `py tests/desktop_smoke.py` launches a disposable dashboard and browser profile, exercises the connection, verifies a blocked site and an accessible notes page, and checks that the draft survives the end of the session.

