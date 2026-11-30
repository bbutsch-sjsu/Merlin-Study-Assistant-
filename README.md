# Study Assistant

Open **Study Assistant - Rust Prototype** on the desktop. **Start session** opens a dedicated study profile in the default Windows browser. The standalone Rust timer has dark, light and system appearance options.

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

