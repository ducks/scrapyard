CREATE TABLE IF NOT EXISTS publications(
 owner INTEGER NOT NULL,
 build TEXT NOT NULL,
 slug TEXT NOT NULL,
 listed INTEGER NOT NULL CHECK(listed IN (0,1)),
 published INTEGER NOT NULL DEFAULT(unixepoch()),
 PRIMARY KEY(owner,build), UNIQUE(owner,slug),
 FOREIGN KEY(owner,build) REFERENCES builds(owner,id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS public_recent ON publications(listed,published DESC);
