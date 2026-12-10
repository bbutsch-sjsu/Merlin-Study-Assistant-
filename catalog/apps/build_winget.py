"""Build the offline app classification table from a WinGet source.msix snapshot."""
import collections
from contextlib import closing
import hashlib
import sqlite3
import sys
import tempfile
import zipfile
from pathlib import Path


CATEGORY_TAGS = {
    "Browser": "web-browser webbrowser browser-extension",
    "Messaging": "instant-messaging messenger chat-client team-chat irc-client voice-chat",
    "Meetings": "video-conferencing videoconferencing video-meetings online-meetings",
    "Email": "email-client e-mail-client mail-client email",
    "AI assistant": "ai-assistant ai-chatbot llm-client ai-coding-assistant",
    "Game launcher": "game-launcher gaming-launcher",
    "Game": "videogame video-game",
    "Game tools": "game-emulator game-modding games-emulator",
    "File tools": "file-manager file-transfer compression archiver archive backup cloud-storage",
    "Media": "media-player music-player video-player music-streaming podcast-player iptv",
    "Creative tools": "image-editor photo-editor video-editor graphics-editor graphic-design cad",
    "Development": "developer-tools code-editor programming-language version-control vcs ide database",
    "Productivity": "productivity note-taking markdown-editor office-suite calendar pdf-reader",
    "Education": "education e-learning flashcards language-learning",
    "Connectivity": "remote-desktop remote-access sftp ssh vpn",
    "Security & privacy": "password-manager antivirus encryption firewall authenticator",
    "System tools": "system-monitor system-utility system-tools disk-utility",
    "Accessibility": "accessibility screen-reader speech-to-text",
}


def normalize(value):
    return "".join(c for c in value.lower() if c.isalnum())


def build(source):
    with tempfile.TemporaryDirectory() as temporary, zipfile.ZipFile(source) as archive:
        database = archive.extract("Public/index.db", temporary)
        with closing(sqlite3.connect(database)) as db:
            return list(classify(db))


def classify(db):
    names = dict(db.execute("""
        SELECT i.id, n.name FROM manifest m JOIN ids i ON i.rowid = m.id
        JOIN names n ON n.rowid = m.name ORDER BY m.rowid
    """))
    tags = collections.defaultdict(set)
    for package, tag in db.execute("""
        SELECT DISTINCT i.id, t.tag FROM tags_map x JOIN tags t ON t.rowid = x.tag
        JOIN manifest m ON m.rowid = x.manifest JOIN ids i ON i.rowid = m.id
    """):
        tags[package].add(tag.lower())

    categories = {}
    tag_rules = {category: set(values.split()) for category, values in CATEGORY_TAGS.items()}
    for package, values in tags.items():
        # A generic tag is weak evidence. Favor specific tags and omit unresolved ties.
        scores = {category: sum(2 if "-" in tag else 1 for tag in values & rule)
                  for category, rule in tag_rules.items()}
        best = max(scores.values())
        winners = [category for category, score in scores.items() if score == best]
        if best and len(winners) == 1:
            categories[package] = winners[0]

    owners = collections.defaultdict(set)
    for table, column, prefix in (
        ("pfns", "pfn", "family"),
        ("productcodes", "productcode", "product"),
    ):
        for package, identity in db.execute(f"""
            SELECT DISTINCT i.id, v.{column} FROM {table}_map x
            JOIN {table} v ON v.rowid = x.{column}
            JOIN manifest m ON m.rowid = x.manifest JOIN ids i ON i.rowid = m.id
        """):
            if prefix == "product" and not identity.startswith("{"):
                continue
            if normalized := normalize(identity):
                owners[f"{prefix}:{normalized}"].add(package)
    for package, name, publisher in db.execute("""
        SELECT DISTINCT i.id, n.norm_name, p.norm_publisher
        FROM manifest m JOIN ids i ON i.rowid = m.id
        JOIN norm_names_map nm ON nm.manifest = m.rowid
        JOIN norm_names n ON n.rowid = nm.norm_name
        JOIN norm_publishers_map pm ON pm.manifest = m.rowid
        JOIN norm_publishers p ON p.rowid = pm.norm_publisher
    """):
        # The index spells architecture as a suffix, unlike some installed product records.
        for installed_name in (name, name.removesuffix("(X64)").removesuffix("(X86)").removesuffix("(ARM64)")):
            left, right = normalize(installed_name), normalize(publisher)
            if left and right:
                owners[f"name:{left}|{right}"].add(package)

    for key, packages in sorted(owners.items()):
        if len(packages) == 1:
            package = next(iter(packages))
            name, category = names[package], categories.get(package)
            if category and not any(c in name for c in "\t\r\n"):
                yield key, package, name, category


if __name__ == "__main__":
    source = Path(sys.argv[1])
    rows = build(source)
    output = Path(__file__).with_name("winget.tsv")
    output.write_text("".join("\t".join(row) + "\n" for row in rows), encoding="utf-8", newline="\n")
    with source.open("rb") as data:
        digest = hashlib.file_digest(data, "sha256").hexdigest()
    print(f"{len(rows)} identities for {len({row[1] for row in rows})} WinGet packages, SHA-256 {digest}")
