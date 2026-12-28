# Neo War — Game Design

This document defines the rules of the game. How they are implemented is in [ARCHITECTURE.md](ARCHITECTURE.md).

**Every number here is a default value in the game configuration.** The admin can change all of them. They are first guesses meant to make the game playable, not a finished balance.

## 1. Core loop

```text
merge units ──> fight ──> loot ──> build / research ──> train more units
     ^                                                        │
     └────────────────────────────────────────────────────────┘
                 later: march onto the world map
```

A new player starts with 16 level-1 soldiers on a small island with a few bandit camps and nothing else. The stages of progression are:

1. **Bare island.** Merge soldiers, beat bandits, collect loot.
2. **HQ.** Build the HQ. This unlocks building, the tech tree and marches.
3. **Branches.** Research unlocks army buildings, then navy, then air force.
4. **Advanced base.** Hospital, Repair Center, Tech Center, Command Center, Communication Center, Special Force Center.
5. **World.** Gather, fight pirates, raid other players.

## 2. Resources and items

| Name | Kind | Used for | Sources |
|---|---|---|---|
| Gold | basic | Training all branches, buildings, research | Bandits, pirates, gathering, raids |
| Food | basic | Training army | Same |
| Oil | basic | Training navy and air force, buildings | Same |
| Gems | special | Special forces, special weapons, hiring heroes | Rare drops, rare world nodes |
| Pearls | special | Special forces, special weapons | Rare drops, rare world nodes |
| Build tools | item | Constructing and upgrading buildings | Drops |
| Tech crates | item | Weapon and armour upgrades at the Tech Center | Drops |

There are no storage caps. The one passive income is the Mint's gold (§4).

## 3. The island

### Grid

- A square tile grid drawn in isometric (diamond) projection.
- Starts at **12×12**. Each HQ level adds 2 to each side, up to **24×24** at HQ level 6.
- A tile holds one thing: a unit, part of a building, or a bandit camp.
- Units and buildings can be moved to any free tile at no cost, by dragging them. Bandit camps cannot be moved.
- All three branches stand on the same grid. Ships and planes on land are an accepted abstraction.

### Units

A unit is defined by **branch** (army, navy, air), **level** (1 and up) and a **special** flag.

- **Merge:** drag a unit onto another with the same branch, level and special flag. The two become one unit of the next level on the target tile. The same drag merges every other pair of units like them on the island: they are paired in the order they were made, the newer of each pair gains the level where it stands, and with an odd number one is left as it was. Units away on a march take no part, and the results are not merged again.
- **Level cap:** a merge is refused if the result would exceed the branch's level cap. The cap is `4 + level of the branch's cap building` (Camp, Shipyard or Airfield), never above the global maximum of 20.
- **Strength:** each level multiplies hit points and attack by **2.2**. Two level-3 units merged into one level-4 unit are 10% stronger than they were apart, and take one tile instead of two. That is the reason to merge.
- A unit is in one of these places: **on the grid** (idle), **on the grid but away** (on a march; the tile stays reserved), **in the reserve**, or **wounded** (it keeps its tile, and can do nothing until healed).

### Unit names

Every level of every branch has a name as well as its number, so a player sees "Tank" rather than "army level 11". The client shows both, for example "Tank (Lv 11)". Names are display data in `GameConfig`, one list of 20 per branch, so the admin can rename them; rules only ever use branch and level.

Grunt, Grenadier, Machine Gunner, Armored Car, Tank, Gunboat, Destroyer, Carrier, Helicopter, Fighter and Stealth Fighter were named in the request (2026-12-22). The other names, and the level each name sits at, are suggestions to be corrected.

| Level | Army | Navy | Air force |
|---|---|---|---|
| 1 | Grunt | Patrol Boat | Scout Drone |
| 2 | Rifleman | Gunboat | Helicopter |
| 3 | Grenadier | Torpedo Boat | Gunship |
| 4 | Machine Gunner | Corvette | Biplane |
| 5 | Mortar Team | Frigate | Fighter |
| 6 | Sniper | Destroyer | Interceptor |
| 7 | Jeep | Submarine | Dive Bomber |
| 8 | Armored Car | Light Cruiser | Jet Fighter |
| 9 | Half-track | Heavy Cruiser | Strike Fighter |
| 10 | Light Tank | Missile Cruiser | Attack Helicopter |
| 11 | Tank | Battlecruiser | Bomber |
| 12 | Heavy Tank | Battleship | Heavy Bomber |
| 13 | Tank Destroyer | Attack Submarine | Multirole Fighter |
| 14 | Rocket Artillery | Escort Carrier | Stealth Fighter |
| 15 | Main Battle Tank | Carrier | Strategic Bomber |
| 16 | Missile Launcher | Missile Destroyer | Stealth Bomber |
| 17 | Siege Tank | Nuclear Submarine | Air Superiority Fighter |
| 18 | Assault Mech | Supercarrier | Hypersonic Fighter |
| 19 | Heavy Mech | Dreadnought | Orbital Bomber |
| 20 | Titan | Leviathan | Sky Fortress |

A special-forces unit keeps its level name with a prefix, for example "Elite Sniper".

### Reserve

The reserve is an off-grid pool. A newly trained unit goes there when the island has no free tile. The player puts them from the reserve onto free tiles. Units in the reserve do not fight, defend or merge. This means a full grid never blocks a training or healing timer.

## 4. Buildings

Building and upgrading cost gold, food (half as much as gold) and oil, and take no time: a building stands, or has its new level, as soon as it is paid for (ADR-041). Only training and research take time. Upgrading also costs build tools (the first construction of a building needs none, so a random drop never blocks a new player). Every building's level is limited by the HQ level. A training building (Barracks, Dock, Hangar) and the Mint can also be raised several levels by one order: as many as the HQ allows and the player can pay, for the sum of their costs.

| Building | Effect of its level |
|---|---|
| **HQ** | Grid size, maximum level of other buildings, number of march slots, force size. Its own upgrade requires a minimum player level. |
| **Camp** / **Shipyard** / **Airfield** | Level cap of army / navy / air units. Highest level that can be trained directly. |
| **Barracks** / **Dock** / **Hangar** | How many army / navy / air units can be in training at once. |
| **Hospital** | Capacity for wounded army units; healing speed. |
| **Repair Center** | Capacity for damaged navy and air units; repair speed. |
| **Tech Center** | Unlocks and limits weapon and armour upgrades. |
| **Command Center** | Number of heroes the player can own. |
| **Communication Center** | Vision radius on the world map. |
| **Special Force Center** | Allows converting army units to special forces; limits the level that can be converted. |
| **Mint** | Makes gold every second (`buildings.mint_gold_per_second` for each level, 0.25 by default: a coin every four seconds at level 1, one a second at level 4), also while the player is away. A part of a coin is kept until it is whole. Needs no research. |

The three branches are deliberately one pattern: a **cap building** sets how good units may be, and a **capacity building** sets how many train at once.

Only one of each building, except capacity buildings: the HQ level sets how many Barracks, Docks and Hangars are allowed.

### Training

- Training needs the branch's capacity building.
- Cost per unit: army uses gold and food; navy and air use gold and oil.
- A unit can be trained directly at any level from 1 up to `level cap − 2`. Cost and time double with each level, so training high is a convenience, not a discount.
- Each capacity building has its own queue: up to five units can be ordered in it at a time (`training.queue`). As many train at once as that building has levels; the rest wait their turn, in the order they were ordered. An order is paid when it is made.
- A unit keeps a tile from the moment it is ordered: the free tile nearest its building, shown faded with the time it still needs. Nothing else can stand there, and the finished unit appears on it. Ordered on a full island it keeps none, and when done takes a free tile or goes to the reserve.

### HQ defaults

| HQ level | Grid | March slots | Force size (units) |
|---|---|---|---|
| none | 12×12 | 0 | 8 (island fights only) |
| 1 | 14×14 | 1 | 10 |
| 2 | 16×16 | 1 | 12 |
| 3 | 18×18 | 2 | 14 |
| 4 | 20×20 | 2 | 16 |
| 5 | 22×22 | 3 | 18 |
| 6 | 24×24 | 3 | 20 |
| 7–10 | 24×24 | 4 at level 8 | +2 per level |

## 5. Tech tree

One tree holds all research. A node has prerequisites (other nodes, HQ level, sometimes a building), a cost, a duration, and an effect. One node is researched at a time.

Two kinds of node:

- **Unlock nodes** cost gold, food (half as much as gold) and oil. They make a building or a feature available: Camp and Barracks, Shipyard and Dock, Airfield and Hangar, Hospital, Repair Center, Tech Center, Command Center, Communication Center, Special Force Center.
- **Upgrade nodes** have several levels and cost tech crates plus gold and food. Each level costs and takes 1.6 times the one before (`tech.level_factor`): a level always adds the same 5%, so its price rises more gently than a building's, which doubles. They need the Tech Center, and their level cannot exceed the Tech Center's level. They raise one stat for one branch: attack, hit points, training speed, or march speed.
- **Special weapons** are three more upgrade nodes, one for each branch, paid in gems and pearls instead of tech crates: 20 of each times the level. A level adds 4% attack to the branch, added to what its Weapons node gives, and there are five, so +20% at the most. Each needs the Special Forces node and its branch's own (ADR-057).

The tech tree screen shows every node with its state (locked, available, in progress, done), cost, missing requirements and remaining time.

Suggested shape of the unlock path:

```text
HQ 1 ── Camp & Barracks ── Hospital ── Tech Center ── Special Force Center
  │            │
  │            └── Shipyard & Dock ── Repair Center ── Airfield & Hangar
  │
  └── Command Center ── Communication Center
```

## 6. Combat

All combat is resolved instantly by the server, with no player input during the fight. The client plays the result back from a battle report.

### Forces

A **force** is a set of units, up to the player's force size, plus at most one hero. Units of the same branch, level and special flag form a **stack**.

A unit's stats are:

```text
hp     = base_hp[branch]     × 2.2^(level−1) × special × (1 + tech + hero)
attack = base_attack[branch] × 2.2^(level−1) × special × (1 + tech + hero)
```

`special` is 1.5 for special forces and 1 otherwise. `tech` and `hero` are percentage bonuses.

### Resolution

1. The fight runs for at most **10 rounds**.
2. In each round both sides attack at the same time. Each stack deals `attack × units alive`, varied by ±5% from a seeded random number.
3. A stack's damage is split across enemy stacks in proportion to their remaining hit points.
4. Damage against a branch that the attacker counters is multiplied by **1.25**.
5. A side with no hit points left has lost. If both sides still stand after the last round, the **defender wins**.
6. Units lost from a stack are `damage taken ÷ unit hp`, rounded down. The side that is wiped out loses everything it brought.

Counter triangle: **army beats air force, air force beats navy, navy beats army.**

The random seed is stored in the battle report, so any fight can be replayed exactly and tested.

### Casualties

Lost units are split into wounded and dead:

| Situation | Wounded share |
|---|---|
| Fight against bandits on the player's own island | 100% |
| World map fight against pirates | 70% |
| PvP, attacker | 50% |
| PvP, defender | 70% |

Wounded army units go to the Hospital; wounded navy and air units go to the Repair Center. Each has a capacity. **Wounded units beyond capacity die.** Without the building, a base capacity of 10 applies.

Healing costs a fraction of the unit's training cost and takes time. A wounded unit stays on its tile, which nothing else can take; healed, it stands there again.

## 7. Island bandits

- A new island has **6 bandit camps**, levels 1 to 6, on fixed tiles.
- The player picks units for a force and attacks. The fight is instant; there is no march.
- A defeated camp stays on its tile, faded, with a countdown, and **respawns after 30 minutes** at a level based on the player's level.
- Victory gives player XP and one roll on the loot table for that camp level.
- By default there are **20 camp levels**. The six camps come back at two below to three above the player's level, so the highest is met at player level 17. Up to level 10 a camp is a handful of low units, there to be beaten; from level 11 its force is a match for a player of that level, and ends at fourteen units of level 12 (ADR-054).

### Stronghold

From player level 20 there is always one more fight: the bandit stronghold, opened from the rail on the left (ADR-058). It is held by 28 units of level 12, and every time it falls it comes back a tenth stronger in attack and hit points, at once and without end. Each stage pays 10 gems and 10 pearls, once, and nothing else: no XP, so it does not hurry the climb. A lost fight costs the units and leaves the stage standing.

### Loot

A loot table per enemy level defines:

- a range of gold, food and oil (always granted);
- a range of build tools and of tech crates (always granted), and a chance of one more of each;
- a chance for gems and for pearls, with a random amount.

The default tables follow the level. What a camp gives is a share of what its force would cost to train: 20–30% of it in gold, 20–30% in food and 10–15% in oil, so a camp twice as strong pays twice as much. Every victory gives some of everything; rarity is in the amount (ADR-050). A camp of level L gives 1 to 1 + L/2 build tools, 1 to 1 + L/3 tech crates, 1 to 1 + L/4 gems and 1 to 1 + L/5 pearls (divisions rounded down): one of each at level 1, up to 6, 4, 3 and 3 at level 10. Pirates on the world map, a march away, pay half as much again and drop like a camp three levels higher. Above level 10 (bandits to 20, pirates to 14) forces double from level to level but what they pay in gold, food and oil rises by a fifth a level: loot that doubled would pay for the whole game in a few fights.

### Player level

XP comes from winning fights. Player level gates HQ upgrades and sets the level of respawning bandits.

The default table is paced for a month of steady play, an hour a day in three sittings (ADR-053): the first levels come within a sitting, level 20 needs 70,000 XP, and a bot playing that way holds HQ 8 after eight or nine days, HQ 10 after twenty-one to twenty-three, and has everything at its highest level after twenty-nine or thirty (ADR-057).

## 8. Special forces

At the Special Force Center, an idle army unit can be converted into a special-force unit of the same level.

- Cost: a large amount of gold, food and oil, plus gems and pearls. It scales with unit level.
- Effect: ×1.5 hit points and attack.
- Special units merge only with special units of the same level.
- Army only.

## 9. Heroes

Heroes are hired at the Command Center for gold and gems, from a list of hero templates in the configuration; by default 500 gold and 25 gems each.

- A hero belongs to one branch and gives percentage bonuses, for example attack, hit points, march speed or training speed.
- A hero is either **assigned to a march** (bonuses apply to that branch's units in the force) or **stationed at base** (bonuses apply to island defence and training).
- A march takes at most one hero, named when it is sent, and may go without one. One hero at base is the **leader**, whose bonuses apply to attacks on the island's own bandit camps. As built, a hero away on a march still gives the training bonus (ADR-026).
- Heroes gain XP from battles and level up, which raises their bonuses.
- The Command Center level sets how many heroes a player may own.

## 10. World map

### Layout

- One shared square grid, **256×256** cells, mostly sea, drawn in the same isometric style.
- A cell holds at most one object: a **player island**, a **pirate camp**, or a **resource node**.
- A new player's island is placed on a free cell at least 6 cells from any other island (`world.island_spacing`), and within 16 cells of one of them (`world.neighbour_within`; 0 = anywhere), so that players find each other: a Communication Center of level 2 sees that far (ADR-061).
- The server keeps pirate camps and resource nodes at a target density, replacing defeated camps and emptied nodes elsewhere.
- A camp replaced elsewhere leaves a player's own corner of the map empty, so **once an hour** the server also sees that every island has a pirate camp its owner can take on within 8 cells, and adds one where there is none (ADR-055). Such a camp is of any level up to one more than half its owner's level, low levels the common ones as on the rest of the map; a camp stronger than that does not count as there. Both numbers are in the config.

### Fog of war

- A player sees every object within the **vision radius** of their island: 8 cells by default, plus 4 per Communication Center level.
- A player also sees within 2 cells of their own marches.
- Everything else is fog. **The server does not send fogged objects**, so a modified client cannot reveal them.
- Other players' marches are visible only while inside the visible area.

### Marches

A march sends a force from the player's island to a target cell and back.

- The player needs a free march slot. Slots come from the HQ level.
- Travel time is distance divided by the speed of the slowest branch in the force. By default the army covers 600 cells an hour, the navy 900 and the air force 1,800: ten cells take the army a minute.
- Units on a march stay on their tiles, greyed out, and cannot merge, move or defend.
- A march can be recalled while travelling out; it turns around from where it is. A march that is gathering can be recalled too: it leaves with what it has gathered so far.

| Mission | At arrival |
|---|---|
| **Attack pirates** | Fight. On a win, XP at once and loot carried home; the camp is removed. The march returns; if every unit was lost it ends there. |
| **Gather** | The march occupies the node and gathers over time, up to its carry capacity or the node's remaining amount, then returns. A node holds one march at a time. By default a unit carries 400 for each of its levels; a gold, food or oil field holds 4,000–12,000 and gives 4 a second, gems and pearls one a minute. There are as many oil fields as food or gold ones (400 each). Every 15 minutes (`world.node_refresh_minutes`) each gold, food and oil field nobody is gathering from is full again; a field gathered to nothing stays on the map, empty and closed to marches, until then. Every island has at least two fields of each of the three within its starting sight (`world.fields_near_island`): the server adds what chance left out. A server that starts fills every field at once and brings back every beaten bandit camp. Gems and pearls are not refilled: an emptied one is gone and a new one appears elsewhere within a minute. |
| **Raid player** | Fight against the island's defence (below). On a win, carry off loot. The march returns. |

Basic nodes give gold, food or oil. Special nodes give gems or pearls; they are much rarer and hold much less.

Attacking a march while it gathers is out of scope for version 1.

### PvP

- **Defence:** all idle units on the defender's island fight as one force, with the hero stationed at base. Units that are away, in the reserve or wounded do not fight. The force-size limit does not apply to defence.
- **Loot:** the winner takes up to 20% of the defender's gold, food and oil, limited by the force's carry capacity. Gems, pearls and items are never stolen. Buildings are never damaged.
- **Peace shield:** a new account has a 48-hour shield. A shielded island cannot be raided. The shield ends at once if its owner starts a raid on a player.
- **After a defeat:** the defender gets an 8-hour shield. It ends the same way if its owner starts a raid.
- An offline player is defended automatically by the same rules, and sees the battle report at next login.
- As built (ADR-027): the loot leaves the island at the fight and reaches the raider when the march is home; only the survivors' carry capacity counts. A raid gives no XP. A raid that arrives at an island shielded since the order turns home without a fight. An island with no idle units loses without a round. The island's leader, if at base, is the hero who defends.

## 11. Administration

The admin client covers:

- **Accounts:** create, disable, enable, reset password, set role (admin or player).
- **Configuration:** edit every number in this document, validate, save as a new version, see history, roll back to an earlier version.
- **Inspection:** view any player's state; grant resources and items (for testing and support).

A configuration change applies to actions taken after it. Timers that are already running keep their end time.

A config remembers which set of defaults it started from (`balance`). When a build ships a new balance, a server whose stored config is behind it stores the build's defaults as a new version at start. The versions before it stay in the history, where the admin can look at them and bring numbers back (ADR-043).

## 12. Deliberately left out of version 1

Alliances, chat, mail, leaderboards, events, trading, production buildings other than the Mint, storage caps, scouting, attacking gatherers, island relocation, building destruction, navy-only sea travel rules, and special forces for navy and air.

## 13. The guest sandbox

A visitor without an account presses **Play as guest** on the sign-in screen and gets a new island in the sandbox: a second world map, apart from the real one, with its own pirates and fields and no real players.

- A guest game lasts **15 minutes** (`sandbox.guest_minutes`), shown as a countdown. At zero the island and everything on it are gone and a new game starts from nothing. Signing out ends it early.
- At most **20 guests** play at once (`sandbox.max_guests`); another visitor is told the sandbox is full. One address starts one guest game a minute.
- The rules and the numbers are the real game's. Two things differ: a guest's island has no peace shield, and a guest cannot raid another guest.
- The other players are **8 computer players** (`sandbox.npc_players`). Each plays its own island like a careful player — merges, fights bandits it beats without losses, researches, builds, trains — gathers from the nearest field, and raids a guest it can see once that guest has played 5 minutes (`sandbox.npc_raid_after_minutes`). A raided guest gets the usual shield, so it happens once in a game. A computer player keeps no shield, so a guest can raid it at any time, and it starts again from nothing every hour (`sandbox.npc_reset_minutes`), each at a different minute.
