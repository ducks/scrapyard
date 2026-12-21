CREATE TABLE IF NOT EXISTS emails(
 owner INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
 email TEXT UNIQUE NOT NULL
);
CREATE TABLE IF NOT EXISTS challenges(
 digest BLOB PRIMARY KEY,
 purpose TEXT NOT NULL CHECK(purpose IN ('register','reset','attach')),
 email TEXT NOT NULL,
 owner INTEGER REFERENCES users(id) ON DELETE CASCADE,
 expires INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS challenge_expiry ON challenges(expires);
