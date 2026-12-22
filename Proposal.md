
# Neo War: Technical Architecture & Development Proposal


## 1. Executive Summary

Neo War is a persistent, real-time multiplayer strategy (4X) and merge-battler game. Players manage an isometric island base, merge military units to upgrade tiers, research technologies, and expand onto a fog-of-war world map for PvE and PvP combat.
To maximize code reuse, type safety, and runtime performance, the entire ecosystem is built as a Rust Cargo Workspace sharing core data models and game rules across the server, game client, and admin tool.

## 2. System Architecture


### 2.1 High-Level Topology

```text
+-------------------+       HTTPS / WSS        +-----------------------+

|    Game Client    | <======================> |                       |
|  (Rust + Bevy)    |     (Protobuf/JSON)      |      API Server       |
+-------------------+                          |    (Rust + Axum)      |

                                               |                       |
+-------------------+       HTTPS / WSS        |  - Authoritative Sim  |

|   Admin Client    | <======================> |  - Lazy Calc Engine   |
|  (Rust + egui)    |                          |  - March Scheduler    |
+-------------------+                          +-----------+-----------+
                                                           |
                                           +---------------+---------------+

                                           |                               |
                                           v                               v
                                +---------------------+         +---------------------+

                                |     PostgreSQL      |         |        Redis        |
                                |  (Persistent State) |         |  (Volatile / Timers)|
                                +---------------------+         +---------------------+
```

### 2.2 Cargo Workspace Structure

Organizing the project into four crates prevents logic drift between client predictions and server validation:
• neowar-shared: Pure Rust library (no_std compatible if needed) containing:
	• Network protocol DTOs (Requests, Responses, WebSocket Events).
	• Deterministic formulas (combat damage, merge requirements, lazy resource math).
	• Game configuration structs (unit stats, building costs, tech tree nodes).
• neowar-server: Authoritative backend powered by Tokio and Axum. Handles authentication, database persistence, combat resolution, and world map timers.
• neowar-client: Cross-platform game client built with Bevy (ECS), rendering the isometric island, drag-and-drop merge grid, and world map.
• neowar-admin: Lightweight desktop utility built with egui (eframe) for user provisioning and live-tuning game balance variables.

## 3. Core Technical Mechanisms


### 3.1 "Offline Background" Engine (Lazy Evaluation)

To support offline progression without running heavy per-second CPU loops for inactive players, the server uses timestamp-based lazy evaluation:
1. Database records store last_collected_at and current hourly_rate for Gold, Food, and Oil.
2. When a player logs in, opens their base, or is scouted/attacked by another player, the server computes:
\(\text{Current\ Resource}=\min (\text{Storage\ Cap},\text{Stored}+(\Delta t\times \text{Rate}))\)
3. Active background tasks in Tokio/Redis are strictly reserved for world-level time-bound events: troop marches, PvP battle arrivals, and Peace Shield expirations.

### 3.2 Authoritative Action Pipeline

The client never mutates game state directly; it sends player intents:
1. Intent: Client sends ClientMsg::MergeUnits { coords: [(2,1), (2,2)] }.
2. Validation: Server checks tile ownership, verifies matching unit types/levels, and checks grid boundaries.
3. Execution: Server updates PostgreSQL state transactionally, increments player XP/power, and broadcasts ServerMsg::GridUpdated back to the client.

### 3.3 Dynamic Admin Configuration

• On first boot, the server seeds a default admin account (via environment variables) and loads a baseline game_config JSONB row in PostgreSQL.
• Using neowar-admin, administrators can create player accounts and modify unit HP, merge ratios, or drop rates.
• Saving changes increments config_version, reloads the server's in-memory Arc<RwLock<GameConfig>>, and pushes a ConfigSync packet to connected clients.

## 4. Game Economy & Balance Constraints


System	Mechanic	Built-in Restriction / Safeguard
Unit Merging	Drag identical units together to tier up.	Merge-2 to prevent exponential unit bloat.
Island Grid	Isometric tile map for buildings & units.	Starts at 12×12 tiles; expands up to 24×24 via HQ upgrades. Forces spatial management.
Combat Triangle	Rock-Paper-Scissors branch counters.	Army > Air Force > Navy > Army (+25% bonus damage to counter spam builds).
Casualties	Injured troops route to Hospital / Repair Center.	Strict Capacity Cap per building level. Overflow casualties are permanently lost.
World Map	Fog of war cleared via Communication Center.	March Queue Limit (1–4 marches) & Stamina Bar prevent map-clearing bots.
PvP Protection	Peace Shield on new accounts.	48-hour shield on account creation; breaks immediately if the player initiates PvP.


## 5. Database Schema Overview (PostgreSQL)

• users: id, username, password_hash, role (Admin | Player), shield_until, stamina, created_at
• player_resources: user_id, gold, food, oil, gems, pearls, last_calculated_at
• inventory_items: user_id, item_type (TechCrate | BuildTool), rarity, quantity
• island_tiles: user_id, x, y, entity_type (Building | Unit | Bandit), entity_id, level, status
• tech_progress: user_id, node_id, current_level, completes_at
• heroes: id, user_id, hero_template_id, level, assigned_branch (Army | Navy | Air)
• world_marches: id, attacker_id, target_coords, fleet_payload (JSONB), departed_at, arrives_at, mission_type
• game_configs: version, config_data (JSONB), updated_by, updated_at

## 6. Phased Development Roadmap


### Phase 1: Foundation & Core Island Loop

• Set up Cargo workspace (shared, server, client, admin).
• Implement JWT authentication, preset admin bootstrap, and user creation flow.
• Build neowar-admin basic UI to view/edit resource rates and unit base stats.
• Implement Bevy isometric tilemap renderer, HQ placement, Barracks training, and drag-and-drop unit merging.
• Integrate PostgreSQL lazy resource calculation.

### Phase 2: PvE Progression & Base Facilities

• Add island bandits/mercenaries with automated turn-based combat resolution on the server.
• Implement drop tables (Gold, Food, Oil, Gems, Pearls, Build Tools, Tech Crates).
• Build Tech Tree UI and unlockable facilities: Hospital, Repair Center, Tech Center, and Command Center (Heroes).
• Implement Special Forces conversion mechanics using rare resources.

### Phase 3: World Map, Fog of War & Multiplayer

• Generate shared world map grid with islands, PvE pirate camps, and resource nodes.
• Implement Communication Center fog-of-war radius calculations.
• Build Redis-backed march scheduler and WebSocket real-time map updates.
• Unlock Navy (Shipyard/Dock) and Air Force (Airfield/Hangar) branches along with PvP island raids and Peace Shields.

## 7. Known Limitations & Mitigations

• Bevy Isometric Input Precision: Screen-to-isometric grid picking can feel clunky on overlapping tall sprites. Mitigation: Use mathematical diamond-grid coordinate projection rather than sprite bounding-box collision for drag-and-drop merging.
• Client Asset Bundle Size: Shipping high-res isometric sprites for every unit level across 3 branches increases binary size. Mitigation: Use texture atlases and color-tinting shaders for tier variations early in development.
If you'd like to move into implementation details, let me know:
• Deployment target (e.g., native desktop binary vs. browser WASM for the Bevy client)
• Which component to scaffold first (e.g., neowar-shared protocol & config structs, SQL migrations, or the Axum server boilerplate)
I can generate the starter Rust code and directory layout for you.
