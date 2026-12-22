-- One row per player; `state` is the whole island (PlayerState) as one document.
CREATE TABLE players (
    user_id    BIGINT      PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    state      JSONB       NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

-- Append-only. The highest version is the live GameConfig.
CREATE TABLE game_configs (
    version    INTEGER     PRIMARY KEY,
    config     JSONB       NOT NULL,
    updated_by BIGINT      REFERENCES users (id) ON DELETE SET NULL,
    updated_at TIMESTAMPTZ NOT NULL
);
