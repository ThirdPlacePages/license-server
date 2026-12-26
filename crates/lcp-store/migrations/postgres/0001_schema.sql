CREATE TABLE publications (
    id TEXT PRIMARY KEY,
    reference TEXT UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('epub', 'pdf')),
    title TEXT,
    media_type TEXT NOT NULL,
    file_key TEXT NOT NULL,
    size BIGINT NOT NULL CHECK (size >= 0),
    sha256 BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
    content_key_kek_id TEXT NOT NULL,
    content_key_nonce BYTEA NOT NULL CHECK (octet_length(content_key_nonce) = 12),
    content_key_sealed BYTEA NOT NULL,
    created_at BIGINT NOT NULL,
    withdrawn_at BIGINT
);

CREATE TABLE licenses (
    id TEXT PRIMARY KEY,
    publication_id TEXT NOT NULL REFERENCES publications (id),
    reference TEXT UNIQUE,
    provider TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('purchase', 'loan')),
    max_end BIGINT,
    renew_period BIGINT CHECK (renew_period > 0),
    issued BIGINT NOT NULL,
    updated BIGINT,
    rights_print BIGINT CHECK (rights_print >= 0),
    rights_copy BIGINT CHECK (rights_copy >= 0),
    rights_start BIGINT,
    rights_end BIGINT,
    publication_href TEXT NOT NULL,
    publication_type TEXT NOT NULL,
    publication_title TEXT,
    publication_length BIGINT NOT NULL CHECK (publication_length >= 0),
    publication_sha256 BYTEA NOT NULL CHECK (octet_length(publication_sha256) = 32),
    hint_url TEXT NOT NULL,
    status_url TEXT,
    text_hint TEXT NOT NULL,
    user_id TEXT,
    user_email_state TEXT CHECK (user_email_state IN ('clear', 'encrypted')),
    user_email TEXT,
    user_name_state TEXT CHECK (user_name_state IN ('clear', 'encrypted')),
    user_name TEXT,
    status TEXT NOT NULL CHECK (status IN ('ready', 'active', 'returned', 'cancelled', 'revoked')),
    status_updated BIGINT NOT NULL,
    ended_at BIGINT,
    version BIGINT NOT NULL CHECK (version >= 1),
    certificate_sha256 BYTEA CHECK (octet_length(certificate_sha256) = 32),
    CHECK ((kind = 'loan') = (max_end IS NOT NULL AND renew_period IS NOT NULL)),
    CHECK ((user_email IS NOT NULL) = (user_email_state IS NOT DISTINCT FROM 'clear')),
    CHECK ((user_name IS NOT NULL) = (user_name_state IS NOT DISTINCT FROM 'clear'))
);

CREATE INDEX licenses_publication_id ON licenses (publication_id, id);
CREATE INDEX licenses_user_id ON licenses (user_id, id);
CREATE INDEX licenses_status ON licenses (status, id);
CREATE INDEX licenses_ended ON licenses (status, ended_at);
CREATE INDEX licenses_rights_end ON licenses (status, rights_end);
CREATE INDEX publications_kek_id ON publications (content_key_kek_id);

CREATE TABLE license_material (
    license_id TEXT NOT NULL REFERENCES licenses (id),
    profile TEXT NOT NULL,
    position BIGINT NOT NULL CHECK (position >= 0),
    content_key_algorithm TEXT NOT NULL,
    user_key_algorithm TEXT NOT NULL,
    kek_id TEXT NOT NULL,
    nonce BYTEA NOT NULL CHECK (octet_length(nonce) = 12),
    sealed BYTEA NOT NULL,
    PRIMARY KEY (license_id, profile),
    UNIQUE (license_id, position)
);

CREATE TABLE devices (
    license_id TEXT NOT NULL REFERENCES licenses (id),
    device_id TEXT NOT NULL,
    device_name TEXT NOT NULL,
    first_registered BIGINT NOT NULL,
    PRIMARY KEY (license_id, device_id)
);

CREATE TABLE events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    license_id TEXT NOT NULL REFERENCES licenses (id),
    event_type TEXT NOT NULL CHECK (event_type IN ('register', 'renew', 'return', 'revoke', 'cancel')),
    device_id TEXT,
    device_name TEXT,
    occurred_at BIGINT NOT NULL
);

CREATE INDEX events_license_id ON events (license_id, id);
CREATE INDEX license_material_kek_id ON license_material (kek_id);
