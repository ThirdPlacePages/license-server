CREATE TABLE publications (
    id TEXT NOT NULL PRIMARY KEY,
    reference TEXT UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('epub', 'pdf')),
    title TEXT,
    media_type TEXT NOT NULL,
    file_key TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0),
    sha256 BLOB NOT NULL CHECK (length(sha256) = 32),
    content_key_kek_id TEXT NOT NULL,
    content_key_nonce BLOB NOT NULL CHECK (length(content_key_nonce) = 12),
    content_key_sealed BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    withdrawn_at INTEGER
) STRICT;

CREATE TABLE licenses (
    id TEXT NOT NULL PRIMARY KEY,
    publication_id TEXT NOT NULL REFERENCES publications (id),
    reference TEXT UNIQUE,
    provider TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('purchase', 'loan')),
    max_end INTEGER,
    renew_period INTEGER CHECK (renew_period > 0),
    issued INTEGER NOT NULL,
    updated INTEGER,
    rights_print INTEGER CHECK (rights_print >= 0),
    rights_copy INTEGER CHECK (rights_copy >= 0),
    rights_start INTEGER,
    rights_end INTEGER,
    publication_href TEXT NOT NULL,
    publication_type TEXT NOT NULL,
    publication_title TEXT,
    publication_length INTEGER NOT NULL CHECK (publication_length >= 0),
    publication_sha256 BLOB NOT NULL CHECK (length(publication_sha256) = 32),
    hint_url TEXT NOT NULL,
    status_url TEXT,
    text_hint TEXT NOT NULL,
    user_id TEXT,
    user_email_state TEXT CHECK (user_email_state IN ('clear', 'encrypted')),
    user_email TEXT,
    user_name_state TEXT CHECK (user_name_state IN ('clear', 'encrypted')),
    user_name TEXT,
    status TEXT NOT NULL CHECK (status IN ('ready', 'active', 'returned', 'cancelled', 'revoked')),
    status_updated INTEGER NOT NULL,
    ended_at INTEGER,
    version INTEGER NOT NULL CHECK (version >= 1),
    certificate_sha256 BLOB CHECK (length(certificate_sha256) = 32),
    CHECK ((kind = 'loan') = (max_end IS NOT NULL AND renew_period IS NOT NULL)),
    CHECK ((user_email IS NOT NULL) = (user_email_state IS 'clear')),
    CHECK ((user_name IS NOT NULL) = (user_name_state IS 'clear'))
) STRICT;

CREATE INDEX licenses_publication_id ON licenses (publication_id, id);
CREATE INDEX licenses_user_id ON licenses (user_id, id);
CREATE INDEX licenses_status ON licenses (status, id);
CREATE INDEX licenses_ended ON licenses (status, ended_at);
CREATE INDEX licenses_rights_end ON licenses (status, rights_end);
CREATE INDEX publications_kek_id ON publications (content_key_kek_id);

CREATE TABLE license_material (
    license_id TEXT NOT NULL REFERENCES licenses (id),
    profile TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    content_key_algorithm TEXT NOT NULL,
    user_key_algorithm TEXT NOT NULL,
    kek_id TEXT NOT NULL,
    nonce BLOB NOT NULL CHECK (length(nonce) = 12),
    sealed BLOB NOT NULL,
    PRIMARY KEY (license_id, profile),
    UNIQUE (license_id, position)
) STRICT;

CREATE TABLE devices (
    license_id TEXT NOT NULL REFERENCES licenses (id),
    device_id TEXT NOT NULL,
    device_name TEXT NOT NULL,
    first_registered INTEGER NOT NULL,
    PRIMARY KEY (license_id, device_id)
) STRICT;

CREATE TABLE events (
    id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    license_id TEXT NOT NULL REFERENCES licenses (id),
    event_type TEXT NOT NULL CHECK (event_type IN ('register', 'renew', 'return', 'revoke', 'cancel')),
    device_id TEXT,
    device_name TEXT,
    occurred_at INTEGER NOT NULL
) STRICT;

CREATE INDEX events_license_id ON events (license_id, id);
CREATE INDEX license_material_kek_id ON license_material (kek_id);
