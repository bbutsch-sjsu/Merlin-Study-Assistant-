# Desktop language assessment

**Keep Rust for the desktop core and JavaScript for the dashboard and Firefox extension.** The hardest parts of Study Assistant are identifying the right running app, exempting the study profile, and minimizing windows across two operating systems. A different language does not supply consistent product names or remove the need for native window APIs.

| Option | What it gives this project | What the team would still own |
|---|---|---|
| Current Rust, Tao and Wry | Keeps the working Windows window controls, Mac AppKit/Accessibility bridge, browser native-messaging host and packaging. Most UI changes already take place in HTML, CSS and JavaScript. | Rust toolchains, platform-specific code, and tests on both operating systems. |
| C# and Avalonia | A credible choice for a team that works mainly in .NET and wants to build a new native-style dashboard. [Avalonia supports Windows and macOS.](https://docs.avaloniaui.net/docs/supported-platforms) | A dashboard migration, Windows interop, Mac Accessibility calls, and repeat testing of the Firefox helper and installers. The browser extension remains JavaScript. |
| TypeScript and Electron | The current HTML interface could carry over. It makes sense when one web-oriented team also wants to own the desktop shell. [Electron uses Chromium's multi-process architecture.](https://www.electronjs.org/docs/latest/tutorial/process-model) | A bundled browser runtime alongside the user's study Firefox, a native helper for window management, and migration of the Rust IPC and packaging. |

This is an architecture assessment. No alternative implementation was benchmarked. If Rust starts preventing groupmates from contributing, try one vertical slice in the proposed stack: identify one app, minimize its window, leave study Firefox untouched, then package and test on both platforms. Compare the implementation effort, installer size, idle memory, and reliability on the same machines before deciding to rewrite.
