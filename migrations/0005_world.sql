-- Where the player's island is on the world map. Null until the player is
-- first loaded by a build that has the map.
ALTER TABLE players
    ADD COLUMN world_x INTEGER,
    ADD COLUMN world_y INTEGER;

-- One row per march that is out. It moves in a straight line from `from` to
-- `to` between `departed_at` and `next_event_at`; a gathering march stands
-- on its target. The units and the hero are in the owner's island; the row
-- is deleted when the march is home.
CREATE SEQUENCE marches_id_seq;

CREATE TABLE marches (
    id            BIGINT           PRIMARY KEY DEFAULT nextval('marches_id_seq'),
    owner_id      BIGINT           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    mission       TEXT             NOT NULL CHECK (mission IN ('attack_pirates', 'gather')),
    state         TEXT             NOT NULL CHECK (state IN ('outbound', 'gathering', 'returning')),
    target_x      INTEGER          NOT NULL,
    target_y      INTEGER          NOT NULL,
    from_x        DOUBLE PRECISION NOT NULL,
    from_y        DOUBLE PRECISION NOT NULL,
    to_x          DOUBLE PRECISION NOT NULL,
    to_y          DOUBLE PRECISION NOT NULL,
    -- What it carries home (Resources).
    cargo         JSONB            NOT NULL,
    departed_at   TIMESTAMPTZ      NOT NULL,
    next_event_at TIMESTAMPTZ      NOT NULL
);

CREATE INDEX marches_due ON marches (next_event_at);
CREATE INDEX marches_owner ON marches (owner_id);

-- The map is sparse: only cells with something on them have a row.
CREATE TABLE world_objects (
    id          BIGINT   GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind        TEXT     NOT NULL CHECK (kind IN ('island', 'pirates', 'node')),
    x           INTEGER  NOT NULL,
    y           INTEGER  NOT NULL,
    -- Pirate camps: their level.
    level       SMALLINT NOT NULL DEFAULT 0,
    -- Islands: whose it is.
    owner_id    BIGINT   UNIQUE REFERENCES users (id) ON DELETE CASCADE,
    -- Resource nodes: what they give, how much is left, and the march
    -- gathering there.
    node        TEXT,
    amount      BIGINT   NOT NULL DEFAULT 0,
    occupied_by BIGINT   REFERENCES marches (id) ON DELETE SET NULL,
    UNIQUE (x, y)
);

CREATE INDEX world_objects_kind ON world_objects (kind);
CREATE INDEX world_objects_occupied ON world_objects (occupied_by) WHERE occupied_by IS NOT NULL;
