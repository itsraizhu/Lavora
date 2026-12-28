-- Lavora Phase 2 server-side opaque browser/native authentication sessions.
-- Only SHA-256 hex digests of raw session tokens are stored (never raw tokens).

CREATE TABLE user_sessions (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL REFERENCES businesses (id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    token_hash TEXT NOT NULL CHECK (char_length(token_hash) = 64),
    user_agent TEXT,
    ip_address TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_accessed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (token_hash),
    FOREIGN KEY (business_id, user_id) REFERENCES users (business_id, id) ON DELETE CASCADE
);

CREATE INDEX idx_user_sessions_user_active
    ON user_sessions (business_id, user_id)
    WHERE revoked_at IS NULL;

CREATE INDEX idx_user_sessions_expires_at
    ON user_sessions (expires_at);
