-- An account has at most one session: signing in replaces the previous one.
-- Existing sessions are dropped, so everyone signs in again once.
DELETE FROM sessions;

DROP INDEX sessions_user_id;
CREATE UNIQUE INDEX sessions_user_id ON sessions (user_id);
