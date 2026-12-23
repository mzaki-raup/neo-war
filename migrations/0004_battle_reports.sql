-- One row per fight. `report` holds the forces, every round, the seed and the outcome.
CREATE TABLE battle_reports (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    attacker_id BIGINT      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- Null when the defender is not a player (bandits, pirates).
    defender_id BIGINT      REFERENCES users (id) ON DELETE SET NULL,
    report      JSONB       NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL
);

CREATE INDEX battle_reports_attacker ON battle_reports (attacker_id, id DESC);
