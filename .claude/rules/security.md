# Security rules

Neo War's surface is accounts, sessions, the admin API and the commands
players send. Read `docs/ARCHITECTURE.md` on authentication before changing
any of it.

## The client is not trusted

- Every command is checked on the server by the same rules the client used to
  preview it. A client check is a convenience.
- The server never takes a result from a client: not a merge outcome, a fight
  result, a finished timer, a price, or the time. It takes an intention
  (`Command`) and computes the rest.
- A response contains only what that player may know. From M6 this is a hard
  requirement: nothing outside a player's view radius is ever returned, and a
  test asserts it.
- Ids in a request are looked up within the caller's own state. A player must
  not be able to name another player's unit, building or march.

## Accounts and sessions

- Passwords are hashed with Argon2id. A password is never logged, returned,
  or compared in a way that reveals whether the name or the password was
  wrong.
- Session tokens are opaque and random, stored hashed, and one per user: a new
  login replaces the previous session.
- Admin routes check the role on every request. An admin cannot disable or
  demote themselves.
- A disabled account's sessions stop working at once.

## Concurrency

- A command runs in one transaction holding that player's row lock. Anything
  touching two players (raids, from M7) locks both in a fixed order.
- Money and loot are never read, computed outside the transaction, and written
  back.

## Secrets

- `infra/.env` is git-ignored and is the only place local credentials live. Never
  copy a value from it into a committed file, a document, a log, a memory note
  or chat. Never commit a real password as a default.
- Test and by-hand runs use made-up credentials on a throwaway database.
- The owner's email address is private: it never goes into a request to an
  outside service, a commit, or a document.

## Input

- Request bodies are size-limited and deserialised into typed structures;
  unknown commands are refused, not ignored.
- A stored config is validated when saved, so a bad one can never be loaded
  by the game. A config that fails validation is rejected whole.
- SQL goes through SQLx bind parameters. No string-built queries.
