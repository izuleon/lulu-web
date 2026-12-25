-- One admin for now (seeded from ADMIN_USERNAME / ADMIN_PASSWORD), but the
-- table allows more later.
CREATE TABLE admin_users (
    id             SERIAL PRIMARY KEY,
    username       TEXT NOT NULL UNIQUE,
    password_hash  TEXT NOT NULL,  -- argon2id PHC string, never plaintext
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT diesel_manage_updated_at('admin_users');

-- `token_hash` is the SHA-256 of the cookie value, so a DB leak does not leak
-- usable session cookies.
CREATE TABLE sessions (
    token_hash  TEXT PRIMARY KEY,
    user_id     INT  NOT NULL REFERENCES admin_users(id) ON DELETE CASCADE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at  TIMESTAMPTZ NOT NULL
);
CREATE INDEX sessions_expires_idx ON sessions (expires_at);
CREATE INDEX sessions_user_idx ON sessions (user_id);
