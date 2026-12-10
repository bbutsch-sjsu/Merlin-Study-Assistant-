"""Offline integrity checks for both platforms, even when the native Mac tests cannot run."""
import pathlib
import re
import unittest

root = pathlib.Path(__file__).resolve().parents[1]
def rows(file):
    return [r.split("\t") for r in (root/"catalog/apps"/file).read_text(encoding="utf-8").splitlines()]

class TestCatalog(unittest.TestCase):
    def test_windows_identifiers_are_unique_and_curated_aliases_keep_precedence(self):
        ids = {exe.lower() for line in (root/"catalog/products.txt").read_text().splitlines() for exe in line.split("|")[2].split(",")}
        for name, category, exe, package in rows("windows.tsv"):
            self.assertTrue(name and category and package and exe.endswith(".exe"))
            self.assertNotIn(exe.lower(), ids)
            ids.add(exe.lower())
        for generic in ["game.exe", "launcher.exe", "java.exe", "electron.exe"]:
            self.assertNotIn(generic,ids)

    def test_mac_bundle_identifiers_and_ranks(self):
        ids = {bid.lower() for bid in re.findall(r'\("([^"]+)", "[^"]+\.exe"\)', (root/"src/desktop/macos.rs").read_text())}
        prev = 0
        for name, category, bid, token, rank in rows("macos.tsv"):
            self.assertGreater(int(rank),prev)
            self.assertNotIn(bid.lower(),ids)
            self.assertNotIn("*",bid)
            self.assertTrue(name and category and token)
            ids.add(bid.lower())
            prev = int(rank)

    def test_steam_paths_are_scoped_and_unambiguous(self):
        paths = {}
        for appid, name, folder, exe in rows("steam-windows.tsv"):
            self.assertRegex(appid,r"^steam:\d+$")
            self.assertTrue(name and exe.lower().endswith(".exe"))
            self.assertNotIn("/",folder)
            key = pathlib.PurePosixPath(folder,exe)
            self.assertFalse(key.is_absolute())
            self.assertNotIn("..",key.parts)
            self.assertEqual(paths.setdefault(str(key).lower(),appid),appid)
        self.assertEqual(paths["counter-strike global offensive/game/bin/win64/cs2.exe"],"steam:730")

    def test_curated_groups_reference_known_app_ids(self):
        ids = {line.split("|")[2].split(",")[0]
               for line in (root/"catalog/products.txt").read_text().splitlines()}
        ids.update(row[2] for file in ("windows.tsv", "macos.tsv") for row in rows(file))
        header, *policy = rows("curated-policy.tsv")
        self.assertEqual(header, ["group", "app_id"])
        self.assertEqual(len(policy), len({tuple(row) for row in policy}))
        for group, identity in policy:
            self.assertIn(group, {"suggested", "messaging", "streaming"})
            self.assertIn(identity, ids | {"steam:*"})
        self.assertNotIn("7zfm.exe", {identity for _, identity in policy})

if __name__ == "__main__":
    unittest.main()
