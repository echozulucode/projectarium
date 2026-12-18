CREATE TABLE IF NOT EXISTS scans (
    root TEXT PRIMARY KEY,
    event TEXT NOT NULL,
    fresh INTEGER NOT NULL,
    generation INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS projects (
    rowid INTEGER PRIMARY KEY,
    checkout TEXT NOT NULL UNIQUE,
    candidate TEXT NOT NULL,
    title TEXT NOT NULL,
    names TEXT NOT NULL,
    commit_time INTEGER,
    first_seen INTEGER NOT NULL,
    checked INTEGER NOT NULL,
    license TEXT NOT NULL,
    evidence TEXT NOT NULL,
    license_stamp TEXT NOT NULL,
    readme_stamp TEXT NOT NULL,
    truncated INTEGER NOT NULL,
    preview TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS membership (
    root TEXT NOT NULL REFERENCES scans ON DELETE CASCADE,
    checkout TEXT NOT NULL REFERENCES projects(checkout) ON DELETE CASCADE,
    PRIMARY KEY(root,checkout)
);
CREATE INDEX IF NOT EXISTS by_checkout ON membership(checkout,root);
CREATE VIRTUAL TABLE IF NOT EXISTS contents USING fts5(names, body);
CREATE TRIGGER IF NOT EXISTS discard_content AFTER DELETE ON projects BEGIN
    DELETE FROM contents WHERE rowid=old.rowid;
END;
PRAGMA user_version=1;
