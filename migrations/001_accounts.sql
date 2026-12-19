CREATE TABLE settings(currency TEXT NOT NULL);
CREATE TABLE users(id INTEGER PRIMARY KEY, username TEXT UNIQUE COLLATE NOCASE NOT NULL, password_hash TEXT NOT NULL);
CREATE TABLE sessions(digest BLOB PRIMARY KEY,owner INTEGER NOT NULL REFERENCES users(id),csrf TEXT NOT NULL,expires INTEGER NOT NULL);
CREATE TABLE builds(owner INTEGER NOT NULL REFERENCES users(id),id TEXT NOT NULL,name TEXT NOT NULL,stage TEXT NOT NULL,description TEXT NOT NULL,share TEXT UNIQUE,PRIMARY KEY(owner,id));
CREATE TABLE acquisitions(owner INTEGER NOT NULL REFERENCES users(id),id TEXT NOT NULL,name TEXT NOT NULL,cost INTEGER CHECK(cost>=0),note TEXT NOT NULL,PRIMARY KEY(owner,id));
CREATE TABLE items(owner INTEGER NOT NULL REFERENCES users(id),id TEXT NOT NULL,model TEXT NOT NULL,category TEXT NOT NULL,cost INTEGER CHECK(cost>=0),note TEXT NOT NULL,acquisition TEXT,PRIMARY KEY(owner,id),FOREIGN KEY(owner,acquisition) REFERENCES acquisitions(owner,id),CHECK(cost IS NULL OR acquisition IS NULL));
CREATE TABLE assignments(owner INTEGER NOT NULL,item TEXT NOT NULL,build TEXT NOT NULL,PRIMARY KEY(owner,item),FOREIGN KEY(owner,item) REFERENCES items(owner,id),FOREIGN KEY(owner,build) REFERENCES builds(owner,id) ON DELETE CASCADE);
PRAGMA application_id=1396920882;
PRAGMA user_version=1;
