# Desktop app catalog

The registry is a local lookup table. The dashboard lists detected and manually added apps. Each recognized app gets a category and an initial rule. Explicit choices survive rescans. An unrecognized app can still have an exact-path rule.

| File | Source and identity | Scope |
|---|---|---|
| [windows.tsv](windows.tsv) | [Scoop Extras](https://github.com/ScoopInstaller/Extras/tree/840a8d2f0f24f66c29c5c27eb62f1fd134ad4732). Display name, category, executable basename, package token. | 1,442 entries with an explicit shortcut executable whose normalized filename matches the product or shortcut name. Ambiguous filenames across candidate packages and generic launchers are excluded. A different vendor can still reuse the same filename. This source supplies no Windows install ranking. |
| [macos.tsv](macos.tsv) | [Homebrew Cask](https://github.com/Homebrew/homebrew-cask/tree/96cb796008d7bb1ba56706b565df87e0333aa01c) and [annual install analytics](https://formulae.brew.sh/analytics/cask-install/365d/). Display name, category, bundle ID, cask token, source rank. | 1,693 ranked casks with one application artifact. Identity comes from an explicit quit identifier or matching preference and saved-state identifiers. The running app is matched by bundle ID. The rank reflects Homebrew events, including upgrades and reinstalls. |
| [steam-windows.tsv](steam-windows.tsv) | First 1,000 app IDs from the [SteamSpy listing](https://steamspy.com/api.php?request=all&page=0), joined to [Ludusavi launch metadata](https://github.com/mtkennerly/ludusavi-manifest). Steam ID, game title, installation folder, executable path. | 710 titles with 788 Windows launch paths. A rule identifies a game within its Steam library directory. Certain titles launch a second process, which can need a separate manual rule. |
| [products.txt](../products.txt) | Maintained project rules and alternate process names. | Windows products and their maintained Mac bundle mappings. Existing user selections keep their IDs. |
| [winget.tsv](winget.tsv) | [WinGet community catalog](https://github.com/microsoft/winget-pkgs). Match key, package ID, display name, category. | 2,716 categorized Windows packages, matched by package family, MSI product code, or exact normalized name and publisher. This metadata enriches display names and categories. New matches use existing exact-path app controls. |
| [curated-policy.tsv](curated-policy.tsv) | Reviewed app IDs and the Steam game catalog. | Suggested, Messaging and Streaming groups. The dashboard applies a group when the student chooses to block it. |

Categories for imported desktop programs come from package descriptions and, on Windows, WinGet tags. **Other desktop apps** means no specific category was assigned confidently. The suggested group covers curated games, launchers and Discord. Discovery preserves saved choices and leaves newly detected apps allowed.

## Measuring the 95% target

A case is one app that a student wants minimized on a specific platform and installation channel. Collect the desired apps **before** showing the catalog, so omissions still count. Include standalone and store installs, launchers and actual game windows, and Mac apps installed outside Applications. Only record volunteered cases. The dashboard sends no inventory.

1. Copy [coverage-template.csv](coverage-template.csv). Record a row for each intended app with platform, app name, intent (`minimize` or `allow`), and the number of represented cases (usually 1).
2. Click **Scan for apps**. Record whether it found the intended app. Select the rule, start a session and bring the actual app window forward. Record whether it minimized. Keep manual-picker recoveries in your notes rather than counting them as automatic discoveries.
3. Repeat with unselected controls, including a similar executable name and the study browser. Record an incorrect minimization even if the intended app also worked.
4. Run `py catalog/apps/coverage.py observations.csv`. Report numerator and denominator per OS. The main measure is the share of intended cases both found and minimized. Report unrelated windows minimized separately. A small groupmate pilot is a regression baseline. Generalizing to 95% of students requires a representative sample.

## Refreshing the snapshots

Use a temporary source directory. Clone Scoop Extras as `extras`, download the [cask API](https://formulae.brew.sh/api/cask.json) as `casks.json` and [analytics JSON](https://formulae.brew.sh/api/analytics/cask-install/365d.json) as `ranks.json`. Run `py catalog/apps/build.py SOURCE_DIRECTORY`. For games, download the SteamSpy listing as `steam-rank.json` and the [Ludusavi manifest](https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml) as `games.yaml`. Run `py catalog/apps/build_games.py SOURCE_DIRECTORY` with PyYAML installed. Neither Python nor a network connection is needed to run the desktop app.

Snapshot SHA-256 values:

```text
casks.json       1f437f753919e51b6a46b68ae3d279c01ad4fe7d39d51d24aada074fb944f6b5
ranks.json       aa53da7c9ee6199a9bd348b486c4200c538e0d8b18402516f2832b8893c5cdcd
steam-rank.json  090ebac0d7f7f82d358003a55109a7f1009f0cda2cd5b3a95cd12cedd36a8d5b
games.yaml       7a96c370a5d9a63f217e91fb8b115ceee8843eedfb6e1f6865fa340223d7a6d6
```

Include the applicable source notices when distributing builds. Review changes to process aliases, bundle identifiers and newly introduced collisions before refreshing.

To refresh the offline WinGet table, download [WinGet's source.msix](https://cdn.winget.microsoft.com/cache/source.msix) and run `py catalog/apps/build_winget.py PATH_TO_SOURCE_MSIX`. The program uses Python's standard library. Review category changes and identity collisions before shipping the new snapshot. The source snapshot used for the current table has SHA-256 `76b8ebb2fa46698d617e7e1a03eaa25e4ef2096d545a7858fe737883ab78101a`.
