//! The mutable game world: map, player, monsters, floor, and turn counter.
//!
//! Every player action goes through [`World::step`]. A step resolves the player
//! action first; if it consumed a turn and the player survived, every monster
//! then takes exactly one AI action in `Vec` order. Blocked moves and descend
//! attempts off the stairs consume nothing.

use std::collections::{BTreeMap, BTreeSet};

use crate::content;
use crate::sim::action::Action;
use crate::sim::ai::{self, AiContext, Decision};
use crate::sim::biome::BiomeId;
use crate::sim::combat;
use crate::sim::entity::{AiState, Monster};
use crate::sim::event::Event;
use crate::sim::item::{Equipment, GroundItem, InvItem, Slot};
use crate::sim::map::{FOV_RADIUS, Map, Tile};
use crate::sim::point::Point;
use crate::sim::procgen;
use crate::sim::progression::Bonuses;
use crate::sim::rng::GameRng;
use crate::sim::skills::{SkillId, Skills};
use crate::sim::spawn;
use crate::sim::status::{self, STATUS_DAMAGE, Status, StatusKind};
use crate::sim::vault;

/// The player's starting and maximum hit points.
const PLAYER_MAX_HP: i32 = 50;
/// The player's attack rating.
const PLAYER_ATTACK: i32 = 7;
/// The player's defense rating.
const PLAYER_DEFENSE: i32 = 2;
/// Maximum number of items the player may carry.
pub const INVENTORY_MAX: usize = 20;
/// Salt for the independent combat RNG stream.
///
/// Odd and disjoint from `procgen::GOLDEN` and every other stream salt, so the
/// combat stream never coincides with the floor seed or the spawn streams.
const COMBAT_SEED_SALT: u64 = 0xC0B1_7A11_5EED_1E55;
/// Salt for the independent monster-spawn RNG stream.
const SPAWN_SEED_SALT: u64 = 0x5EED_5EED_5EED_5EED;
/// Salt for the independent vault-guard RNG stream.
const VAULT_GUARD_SEED_SALT: u64 = 0x6A17_5EED_6A17_5EED;
/// Salt for the independent boss/miniboss RNG stream.
const BOSS_SEED_SALT: u64 = 0xB055_5EED_B055_5EED;
/// Salt for the deterministic potion/scroll disguise assignment.
const DISGUISE_SEED_SALT: u64 = 0xD15C_0D15_C0DE_5EED;
/// Base number of monsters on floor one.
const SPAWN_BASE: u32 = 3;
/// Extra monsters per floor beyond the first.
const SPAWN_PER_FLOOR: u32 = 2;
/// Hard cap on monsters per floor.
const SPAWN_MAX: u32 = 18;
/// Preferred minimum Chebyshev distance between the player start and a spawn.
const SPAWN_MIN_DISTANCE: i32 = 10;
/// Every this many floors, the biome boss spawns in addition to the regular pool.
const BOSS_FLOOR_PERIOD: u32 = 3;
/// Preferred boss clearance from the player start.
const BOSS_MIN_DISTANCE: i32 = 12;
/// Relaxed clearance for a boss on tiny maps.
const BOSS_RELAXED_DISTANCE: i32 = 8;
/// Shallowest floor that may host a miniboss.
const ELITE_MIN_FLOOR: u32 = 2;
/// Chance of a miniboss on a non-boss floor, in percent.
const MINIBOSS_CHANCE_PERCENT: u8 = 15;
/// Preferred miniboss clearance from the player start.
const MINIBOSS_MIN_DISTANCE: i32 = 10;
/// Base number of turns a floor allows before the doom clock runs out.
const DOOM_BASE_TURNS: u32 = 240;
/// Extra doom turns granted by each floor beyond the first.
const DOOM_TURNS_PER_FLOOR: u32 = 40;
/// Turns between extra monsters once the doom clock has run out.
const DOOM_SPAWN_INTERVAL: u32 = 25;
/// Preferred doom-spawn clearance from the player.
const DOOM_SPAWN_MIN_DISTANCE: i32 = 10;
/// Relaxed doom-spawn clearance on tiny maps.
const DOOM_SPAWN_RELAXED_DISTANCE: i32 = 6;
/// Salt for the independent doom RNG stream.
const DOOM_SEED_SALT: u64 = 0xD00D_5EED_D00D_5EED;

/// Player state on the current floor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// Current position on the floor.
    pub pos: Point,
    /// Current hit points.
    pub hp: i32,
    /// Base maximum hit points, before equipment bonuses.
    pub max_hp: i32,
    /// Base attack rating, before equipment bonuses.
    pub attack: i32,
    /// Base defense rating, before equipment bonuses.
    pub defense: i32,
    /// Carried items, capped at [`INVENTORY_MAX`].
    pub inventory: Vec<InvItem>,
    /// Currently worn equipment.
    pub equipment: Equipment,
    /// Active timed status effects.
    pub statuses: Vec<Status>,
}

impl Player {
    /// Attack rating including equipment and active status bonuses.
    pub fn attack_total(&self) -> i32 {
        self.attack
            + self.equipment_bonus(|item| item.attack)
            + status::attack_bonus(&self.statuses)
    }

    /// Defense rating including equipment bonuses.
    pub fn defense_total(&self) -> i32 {
        self.defense + self.equipment_bonus(|item| item.defense)
    }

    /// Maximum hit points including equipment bonuses.
    pub fn max_hp_total(&self) -> i32 {
        self.max_hp + self.equipment_bonus(|item| item.max_hp)
    }

    /// Sums one template bonus across every worn slot.
    fn equipment_bonus(&self, bonus: impl Fn(&content::ItemTemplate) -> i32) -> i32 {
        [
            self.equipment.weapon,
            self.equipment.armor,
            self.equipment.accessory,
            self.equipment.ring,
        ]
        .into_iter()
        .flatten()
        .filter_map(content::item)
        .map(bonus)
        .sum()
    }
}

/// Lifecycle state of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    /// The run is in progress.
    Playing,
    /// The player died; the value records what ended the run.
    Dead {
        /// The cause of death.
        cause: Cause,
    },
}

/// What ended a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A monster landed the killing blow; carries its display name.
    Monster(&'static str),
    /// A lingering status effect drained the last hit point.
    Status(StatusKind),
}

/// State of a single dungeon run.
pub struct World {
    /// The current floor's tile grid.
    pub map: Map,
    /// Player state on the current floor.
    pub player: Player,
    /// Living monsters on the current floor.
    pub monsters: Vec<Monster>,
    /// Items lying on the current floor.
    pub ground: Vec<GroundItem>,
    /// Disguise shown for each unidentified potion/scroll template.
    pub disguises: BTreeMap<&'static str, &'static str>,
    /// Templates the player has identified during this run.
    pub identified: BTreeSet<&'static str>,
    /// Current dungeon depth, starting at 1.
    pub floor: u32,
    /// Number of turns elapsed.
    pub turn: u64,
    /// Seed used to regenerate floors deterministically.
    pub seed: u64,
    /// Monsters killed during the run.
    pub kills: u32,
    /// Experience accumulated from kills.
    pub xp: u32,
    /// Skill experience and levels.
    pub skills: Skills,
    /// Whether the run is still going.
    pub state: GameState,
    /// Turns left on the current floor's doom clock.
    ///
    /// It counts down once per turn that consumes time and stops at zero. A
    /// value above zero means the floor still grants that many turns of calm.
    pub doom_turns: u32,
    /// Whether the doom clock has already run out on the current floor.
    pub doom_started: bool,
    /// Doom-only RNG stream, independent of procgen, spawns, and combat.
    pub(crate) doom_rng: GameRng,
    /// Combat-only RNG stream, independent of procgen and spawns.
    pub(crate) combat_rng: GameRng,
    /// Reusable FOV buffer for monster perception, sized to the map.
    pub(crate) visibility_scratch: Vec<bool>,
}

/// Number of turns `floor` grants before the doom clock runs out.
///
/// The pressure grows with depth: floor one gets [`DOOM_BASE_TURNS`], and every
/// floor beyond it adds [`DOOM_TURNS_PER_FLOOR`]. The value is saturated so a
/// corrupted save can never overflow it.
pub fn doom_for_floor(floor: u32) -> u32 {
    DOOM_BASE_TURNS.saturating_add(floor.saturating_mul(DOOM_TURNS_PER_FLOOR))
}

/// Builds the independent doom RNG stream for `floor`.
///
/// Doom spawns use their own stream, salted away from procgen, loot, monsters,
/// elites, and combat, so no other system shifts where doom monsters appear.
pub fn doom_rng_for(seed: u64, floor: u32) -> GameRng {
    GameRng::new(procgen::floor_seed(seed, floor) ^ DOOM_SEED_SALT)
}

impl World {
    /// Creates a world on floor 1 with no prior identifications.
    #[cfg(test)]
    pub fn new(seed: u64) -> Self {
        Self::new_known(seed, &BTreeSet::new())
    }

    /// Creates a world, seeding identification from a persistent profile.
    ///
    /// Ids in `known` that no longer exist in the content are ignored.
    #[cfg(test)]
    pub fn new_known(seed: u64, known: &BTreeSet<String>) -> Self {
        Self::new_with(seed, known, Bonuses::default())
    }

    /// Creates a world with permanent meta-upgrade bonuses.
    ///
    /// `bonuses` raise the starting maximum hit points (and the starting HP),
    /// attack, and defense. Identical seeds still produce identical dungeons:
    /// bonuses never touch the RNG streams.
    pub fn new_with(seed: u64, known: &BTreeSet<String>, bonuses: Bonuses) -> Self {
        let mut generated = procgen::generate(seed, 1);
        let disguises = build_disguises(seed);
        let mut identified: BTreeSet<&'static str> = BTreeSet::new();

        for id in known {
            if let Some(template) = content::item(id) {
                identified.insert(template.id.as_str());
            }
        }

        let max_hp = PLAYER_MAX_HP + bonuses.max_hp;

        let player = Player {
            pos: generated.player_start,
            hp: max_hp,
            max_hp,
            attack: PLAYER_ATTACK + bonuses.attack,
            defense: PLAYER_DEFENSE + bonuses.defense,
            inventory: Vec::new(),
            equipment: Equipment::default(),
            statuses: Vec::new(),
        };
        let (ground, monsters) =
            populate_floor(seed, 1, &mut generated.map, generated.player_start);
        let visibility_scratch =
            vec![false; usize::from(generated.map.width()) * usize::from(generated.map.height())];

        let mut world = Self {
            map: generated.map,
            player,
            monsters,
            ground,
            disguises,
            identified,
            floor: 1,
            turn: 0,
            seed,
            kills: 0,
            xp: 0,
            skills: Skills::new(),
            state: GameState::Playing,
            doom_turns: doom_for_floor(1),
            doom_started: false,
            doom_rng: doom_rng_for(seed, 1),
            combat_rng: GameRng::new(seed ^ COMBAT_SEED_SALT),
            visibility_scratch,
        };

        world.map.compute_fov(world.player.pos, FOV_RADIUS);
        world
    }

    /// Resolves one player action and the monsters' reactions.
    ///
    /// Order, fixed and deterministic:
    /// 1. a dead player does nothing;
    /// 2. the player action resolves;
    /// 3. a free action (drop, unequip, blocked move) ends here;
    /// 4. the turn advances, HP is clamped, and FOV is recomputed;
    /// 5. skill experience is awarded for the action;
    /// 6. statuses that were already active *before* the action tick (a status
    ///    applied this turn waits until the next turn);
    /// 7. a death from a status ends the turn without any monster AI;
    /// 8. the doom clock ticks down (except on the arrival turn of a descent);
    ///    once it has run out it announces itself once and then keeps summoning
    ///    monsters;
    /// 9. every monster takes one AI action, which may kill the player.
    pub fn step(&mut self, action: Action) -> Vec<Event> {
        let mut events = Vec::new();

        if self.is_dead() {
            return events;
        }

        // Snapshot the statuses active before this action so newly applied ones
        // are never ticked in the same turn they appear.
        let pre_action_statuses: Vec<StatusKind> = self
            .player
            .statuses
            .iter()
            .map(|status| status.kind)
            .collect();

        let mut turn_used = false;
        let mut made_noise = false;
        let mut moved = false;
        let mut descended = false;

        match action {
            Action::Move { dx, dy } => {
                let target = self.player.pos.offset(dx, dy);

                if let Some(index) = self.monster_at(target) {
                    self.player_attacks(index, &mut events);
                    turn_used = true;
                    made_noise = true;
                } else if self.map.is_walkable(target) {
                    self.player.pos = target;
                    turn_used = true;
                    made_noise = true;
                    moved = true;
                } else {
                    events.push(Event::Blocked);
                }
            }
            Action::Wait => turn_used = true,
            Action::Descend => {
                if self.on_stairs() {
                    let next_floor = self.floor + 1;
                    self.load_floor(next_floor);
                    events.push(Event::Descended { floor: next_floor });
                    turn_used = true;
                    made_noise = true;
                    descended = true;
                }
            }
            Action::Pickup => turn_used = self.pickup(&mut events),
            Action::Use(index) => turn_used = self.use_item(index, &mut events),
            Action::Equip(index) => turn_used = self.equip_item(index, &mut events),
            Action::Drop(index) => {
                self.drop_item(index, &mut events);
                // Dropping is free: no turn elapses and monsters stay put.
                return events;
            }
            Action::Unequip(slot) => {
                self.unequip_slot(slot, &mut events);
                // Unequipping is free, like dropping.
                return events;
            }
        }

        if !turn_used {
            return events;
        }

        self.turn += 1;
        self.player.hp = self.player.hp.min(self.player.max_hp_total());
        self.map.compute_fov(self.player.pos, FOV_RADIUS);

        let mut skill_events = Vec::new();
        self.award_action_xp(moved, &events, &mut skill_events);
        events.extend(skill_events);

        if self.tick_statuses(&pre_action_statuses, &mut events) {
            return events;
        }

        // Descending starts the new floor's clock at full: the arrival turn
        // itself is free, like a status applied on the same turn.
        if !descended {
            self.advance_doom(&mut events);
        }

        self.run_ai(made_noise, &mut events);

        events
    }

    /// Ticks the doom clock and summons extra monsters once it has run out.
    ///
    /// [`Event::DoomStarted`] is emitted exactly once per floor, on the turn the
    /// counter reaches zero. From then on a monster joins the floor every
    /// [`DOOM_SPAWN_INTERVAL`] turns. Spawn turns are tied to absolute turn
    /// multiples, so no extra counter has to live in the save: reloading mid-run
    /// keeps the same cadence.
    fn advance_doom(&mut self, events: &mut Vec<Event>) {
        if self.doom_turns > 0 {
            self.doom_turns = self.doom_turns.saturating_sub(1);

            if self.doom_turns == 0 && !self.doom_started {
                self.doom_started = true;
                events.push(Event::DoomStarted);
            }
        }

        if !self.doom_started || self.turn % u64::from(DOOM_SPAWN_INTERVAL) != 0 {
            return;
        }

        self.spawn_doom_monster(events);
    }

    /// Adds one extra monster from the biome pool for the doom clock.
    ///
    /// The position comes from the dedicated [`World::doom_rng`] stream and must
    /// be plain floor: never the player, the stairs, an item, or another
    /// monster. Monsters spawned this way are ordinary biome species, so bosses
    /// and minibosses never appear here.
    fn spawn_doom_monster(&mut self, events: &mut Vec<Event>) {
        let player = self.player.pos;
        let floor = self.floor;
        let biome = self.biome();
        let mut occupied: Vec<Point> = self.monsters.iter().map(|monster| monster.pos).collect();
        occupied.extend(self.ground.iter().map(|item| item.pos));

        let Some(pos) = pick_doom_tile(
            &mut self.doom_rng,
            &self.map,
            player,
            &occupied,
            DOOM_SPAWN_MIN_DISTANCE,
        ) else {
            return;
        };

        let template = pick_template(&mut self.doom_rng, floor, biome);
        let mut monster = Monster::new(template, pos);
        // Doom monsters arrive already hunting the hero instead of waking up
        // later, which is what makes the clock a real threat.
        monster.state = AiState::Chase;
        monster.target = Some(player);
        self.monsters.push(monster);
        events.push(Event::DoomSpawn {
            monster: template.name.as_str(),
        });
    }

    /// Awards skill experience for the action that just resolved.
    ///
    /// XP is derived from the action's own events (never from RNG): a player hit
    /// grants Combat, plus Melee when a weapon is worn; a kill grants Combat;
    /// using a consumable grants Magic; a real move with a monster within FOV
    /// grants Stealth. Wait, Descend, pickup, equip, drop, and unequip grant
    /// nothing.
    fn award_action_xp(&mut self, moved: bool, action_events: &[Event], events: &mut Vec<Event>) {
        let mut combat = 0;
        let mut melee = 0;
        let mut magic = 0;

        for event in action_events {
            match event {
                Event::PlayerHit { .. } => {
                    combat += 2;

                    if self.player.equipment.weapon.is_some() {
                        melee += 2;
                    }
                }
                Event::MonsterKilled { .. } => combat += 5,
                Event::ItemUsed { .. } => magic += 3,
                _ => {}
            }
        }

        // Stealth only trains for a monster the player can actually see: FOV is
        // recomputed before XP is awarded, so `is_visible` already reflects the
        // tile the player just moved onto.
        if moved
            && self.monsters.iter().any(|monster| {
                monster.pos.chebyshev(self.player.pos) <= i32::from(FOV_RADIUS)
                    && self.map.is_visible(monster.pos)
            })
        {
            self.award_skill(SkillId::Stealth, 1, events);
        }

        for (skill, amount) in [
            (SkillId::Combat, combat),
            (SkillId::Melee, melee),
            (SkillId::Magic, magic),
        ] {
            if amount > 0 {
                self.award_skill(skill, amount, events);
            }
        }
    }

    /// Adds skill experience and emits [`Event::SkillRaised`] on a level-up.
    fn award_skill(&mut self, skill: SkillId, amount: u32, events: &mut Vec<Event>) {
        if let Some(level) = self.skills.award(skill, amount) {
            events.push(Event::SkillRaised { skill, level });
        }
    }

    /// Applies per-turn status damage and expires finished statuses.
    ///
    /// Only kinds listed in `pre_action_statuses` tick. Returns `true` when a
    /// status dealt the killing blow, in which case the run ends here and no
    /// monster acts this turn.
    fn tick_statuses(
        &mut self,
        pre_action_statuses: &[StatusKind],
        events: &mut Vec<Event>,
    ) -> bool {
        let mut expired = Vec::new();
        let mut fatal = None;

        for index in 0..self.player.statuses.len() {
            let kind = self.player.statuses[index].kind;

            if !pre_action_statuses.contains(&kind) {
                continue;
            }

            if kind.deals_damage() {
                let damage = STATUS_DAMAGE.min(self.player.hp).max(0);

                if damage > 0 {
                    self.player.hp -= damage;
                    events.push(Event::StatusTicked { kind, damage });
                }

                if self.player.hp == 0 {
                    fatal = Some(kind);
                    break;
                }
            }

            if self.player.statuses[index].remaining > 0 {
                self.player.statuses[index].remaining -= 1;
            }

            if self.player.statuses[index].remaining == 0 {
                expired.push(kind);
            }
        }

        for kind in expired {
            self.player.statuses.retain(|status| status.kind != kind);
            events.push(Event::StatusExpired { kind });
        }

        let Some(kind) = fatal else {
            return false;
        };

        self.state = GameState::Dead {
            cause: Cause::Status(kind),
        };
        events.push(Event::PlayerDiedByStatus { kind });

        true
    }

    /// Resolves the name the player currently perceives for `template_id`.
    ///
    /// Identified items always show their real name. Unidentified potions and
    /// scrolls show their disguises; everything else is never disguised.
    pub fn display_name(&self, template_id: &'static str) -> String {
        if !self.identified.contains(template_id)
            && let Some(appearance) = self.disguises.get(template_id)
        {
            return (*appearance).to_owned();
        }

        content::item(template_id)
            .map(|template| template.name.clone())
            .unwrap_or_else(|| template_id.to_owned())
    }

    /// Picks up the item under the player, if the inventory has room.
    ///
    /// Returns `true` when a turn elapsed.
    fn pickup(&mut self, events: &mut Vec<Event>) -> bool {
        let Some(index) = self
            .ground
            .iter()
            .position(|item| item.pos == self.player.pos)
        else {
            events.push(Event::NothingHere);
            return false;
        };

        if self.player.inventory.len() >= INVENTORY_MAX {
            events.push(Event::InventoryFull);
            return false;
        }

        let template_id = self.ground.remove(index).template_id;
        let display_name = self.display_name(template_id);

        self.player.inventory.push(InvItem { template_id });
        events.push(Event::ItemPicked { display_name });

        true
    }

    /// Equips the inventory item at `index`, swapping out anything worn there.
    ///
    /// Returns `true` when a turn elapsed.
    fn equip_item(&mut self, index: usize, events: &mut Vec<Event>) -> bool {
        let Some(&InvItem { template_id }) = self.player.inventory.get(index) else {
            return false;
        };
        let Some(template) = content::item(template_id) else {
            return false;
        };
        let Some(slot) = Equipment::slot_for(template.kind) else {
            return false;
        };

        let display_name = self.display_name(template_id);
        let cursed = template.cursed;
        let previous = self.player.equipment.get(slot);
        self.player.equipment.set(slot, Some(template_id));

        if let Some(previous_id) = previous {
            self.player.inventory[index] = InvItem {
                template_id: previous_id,
            };
        } else {
            self.player.inventory.remove(index);
        }

        self.player.hp = self.player.hp.min(self.player.max_hp_total());
        events.push(Event::ItemEquipped {
            display_name,
            slot,
            cursed,
        });

        true
    }

    /// Uses the consumable at `index`.
    ///
    /// Returns `true` when a turn elapsed. A full-health heal is a no-op and
    /// neither consumes the item nor marks it as identified.
    fn use_item(&mut self, index: usize, events: &mut Vec<Event>) -> bool {
        let Some(&InvItem { template_id }) = self.player.inventory.get(index) else {
            return false;
        };
        let Some(template) = content::item(template_id) else {
            return false;
        };

        if !matches!(
            template.kind,
            content::ItemKind::Potion | content::ItemKind::Scroll
        ) {
            return false;
        }

        let Some(effect) = template.effect else {
            return false;
        };

        if let content::Effect::Heal(amount) = effect {
            let max_hp = self.player.max_hp_total();

            if self.player.hp >= max_hp {
                events.push(Event::NoEffect);
                return false;
            }

            let heal = i32::try_from(amount).unwrap_or(i32::MAX);
            let healed = (max_hp - self.player.hp).min(heal);
            let display_name = self.display_name(template_id);

            events.push(Event::ItemUsed {
                display_name,
                effect,
            });
            self.player.hp += healed;
            events.push(Event::Healed { amount: healed });
        } else {
            let display_name = self.display_name(template_id);

            events.push(Event::ItemUsed {
                display_name,
                effect,
            });

            match effect {
                content::Effect::MagicMapping => self.map.reveal_all(),
                content::Effect::Blink => self.blink(),
                content::Effect::Strength(turns) => {
                    status::apply(&mut self.player.statuses, StatusKind::Strength, turns);
                    events.push(Event::StatusApplied {
                        kind: StatusKind::Strength,
                        turns,
                    });
                }
                content::Effect::Heal(_) => unreachable!(),
            }
        }

        self.identified.insert(template_id);
        events.push(Event::ItemIdentified {
            id: template.id.as_str(),
            real_name: template.name.clone(),
        });
        self.player.inventory.remove(index);

        true
    }

    /// Drops the inventory item at `index` onto the player's tile.
    ///
    /// Dropping is free: it never consumes a turn or wakes monsters.
    fn drop_item(&mut self, index: usize, events: &mut Vec<Event>) {
        if index >= self.player.inventory.len() {
            return;
        }

        let template_id = self.player.inventory.remove(index).template_id;
        let display_name = self.display_name(template_id);

        self.ground.push(GroundItem {
            pos: self.player.pos,
            template_id,
        });
        events.push(Event::ItemDropped { display_name });
    }

    /// Moves the item worn in `slot` back into the inventory.
    ///
    /// Like dropping, unequipping is free: it never consumes a turn. An empty
    /// slot is a no-op, and a full inventory refuses the item.
    fn unequip_slot(&mut self, slot: Slot, events: &mut Vec<Event>) {
        let Some(template_id) = self.player.equipment.get(slot) else {
            events.push(Event::NoEffect);
            return;
        };

        if self.player.inventory.len() >= INVENTORY_MAX {
            events.push(Event::InventoryFull);
            return;
        }

        let display_name = self.display_name(template_id);
        self.player.equipment.set(slot, None);
        self.player.inventory.push(InvItem { template_id });
        self.player.hp = self.player.hp.min(self.player.max_hp_total());
        events.push(Event::ItemUnequipped { display_name, slot });
    }

    /// Teleports the player to a random walkable tile that is free of monsters.
    fn blink(&mut self) {
        let mut walkable = Vec::new();

        for y in 0..i32::from(self.map.height()) {
            for x in 0..i32::from(self.map.width()) {
                let point = Point::new(x, y);

                if self.map.is_walkable(point)
                    && !self.monsters.iter().any(|monster| monster.pos == point)
                {
                    walkable.push(point);
                }
            }
        }

        if walkable.is_empty() {
            return;
        }

        let index = self.combat_rng.range(0, walkable.len() as i32) as usize;
        self.player.pos = walkable[index];
    }

    /// Moves the player by `(dx, dy)` through [`World::step`].
    ///
    /// Returns `true` only when the player actually changed position; a bump
    /// attack or a blocked move returns `false`.
    ///
    /// Kept as a test-facing wrapper around the event-returning [`World::step`].
    #[cfg(test)]
    pub fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let before = self.player.pos;
        self.step(Action::Move { dx, dy });
        self.player.pos != before
    }

    /// Spends one turn without moving.
    #[cfg(test)]
    pub fn wait(&mut self) {
        self.step(Action::Wait);
    }

    /// Descends when standing on stairs, returning `true` on success.
    #[cfg(test)]
    pub fn descend(&mut self) -> bool {
        let before = self.floor;
        self.step(Action::Descend);
        self.floor != before
    }

    /// Returns `true` when the player stands on a downstairs tile.
    pub fn on_stairs(&self) -> bool {
        self.map.get(self.player.pos) == Some(Tile::StairsDown)
    }

    /// Returns the index of the monster occupying `p`, if any.
    pub fn monster_at(&self, p: Point) -> Option<usize> {
        self.monsters.iter().position(|monster| monster.pos == p)
    }

    /// Returns `true` when the run has ended.
    pub fn is_dead(&self) -> bool {
        matches!(self.state, GameState::Dead { .. })
    }

    /// Returns the biome that owns the current floor.
    pub fn biome(&self) -> BiomeId {
        BiomeId::for_floor(self.floor)
    }

    /// Replaces the current floor with `floor`, its items, and its monsters.
    fn load_floor(&mut self, floor: u32) {
        let mut generated = procgen::generate(self.seed, floor);
        let (ground, monsters) =
            populate_floor(self.seed, floor, &mut generated.map, generated.player_start);

        self.floor = floor;
        self.player.pos = generated.player_start;
        self.monsters = monsters;
        self.ground = ground;
        self.doom_turns = doom_for_floor(floor);
        self.doom_started = false;
        self.doom_rng = doom_rng_for(self.seed, floor);
        self.visibility_scratch.resize(
            usize::from(generated.map.width()) * usize::from(generated.map.height()),
            false,
        );
        self.map = generated.map;
    }

    fn player_attacks(&mut self, index: usize, events: &mut Vec<Event>) {
        let (damage, crit) = combat::damage(
            &mut self.combat_rng,
            self.player.attack_total(),
            self.monsters[index].template.defense,
        );
        let name = self.monsters[index].name();
        let id = self.monsters[index].template.id.as_str();
        self.monsters[index].hp -= damage;
        events.push(Event::PlayerHit {
            monster: name,
            damage,
            crit,
        });

        if !self.monsters[index].is_alive() {
            self.xp = self.xp.saturating_add(self.monsters[index].template.xp);
            self.monsters.remove(index);
            self.kills = self.kills.saturating_add(1);
            events.push(Event::MonsterKilled { monster: name, id });
        }
    }

    fn run_ai(&mut self, heard_noise: bool, events: &mut Vec<Event>) {
        let mut index = 0;

        while index < self.monsters.len() {
            let decision = {
                let occupied: Vec<Point> = self
                    .monsters
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != index)
                    .map(|(_, monster)| monster.pos)
                    .collect();
                let context = AiContext {
                    map: &self.map,
                    player: self.player.pos,
                    occupied: &occupied,
                    heard_noise,
                };

                ai::decide(
                    &mut self.monsters[index],
                    &context,
                    &mut self.combat_rng,
                    &mut self.visibility_scratch,
                )
            };

            match decision {
                Decision::Stay => {}
                Decision::Move(pos) => self.monsters[index].pos = pos,
                Decision::Attack => {
                    if self.monster_attacks(index, events) {
                        return;
                    }
                }
            }

            index += 1;
        }
    }

    /// Resolves one monster attack; returns `true` when it killed the player.
    fn monster_attacks(&mut self, index: usize, events: &mut Vec<Event>) -> bool {
        let (damage, _crit) = combat::damage(
            &mut self.combat_rng,
            self.monsters[index].template.attack,
            self.player.defense_total(),
        );
        let name = self.monsters[index].name();

        events.push(Event::MonsterHit {
            monster: name,
            damage,
        });
        self.player.hp = (self.player.hp - damage).max(0);

        // Every received hit trains Dodge.
        self.award_skill(SkillId::Dodge, 1, events);

        if self.player.hp == 0 {
            self.state = GameState::Dead {
                cause: Cause::Monster(name),
            };
            events.push(Event::PlayerDied { killer: name });
            return true;
        }

        // Roll any on-hit status after the damage. Templates without `on_hit`
        // skip the roll entirely, keeping their RNG stream unchanged.
        if let Some(on_hit) = self.monsters[index].template.on_hit.clone()
            && let Some(kind) = StatusKind::from_id(&on_hit.status)
            && self.combat_rng.chance(on_hit.chance.min(100) as u8)
        {
            status::apply(&mut self.player.statuses, kind, on_hit.turns);
            events.push(Event::StatusApplied {
                kind,
                turns: on_hit.turns,
            });
        }

        false
    }
}

/// Populates `map` for `floor` with its vault, items, and monsters.
///
/// Order is fixed and deterministic:
/// 1. the optional vault stamps its walls and reports loot/guard tiles;
/// 2. vault loot lands on those tiles from the item pool;
/// 3. the regular item spawn skips every vault tile;
/// 4. the regular monster spawn skips loot, guards, and items;
/// 5. vault guards are appended last, so placing a vault never shifts the
///    regular monster stream;
/// 6. the boss or miniboss is appended after the guards from its own stream, so
///    elites never shift the regular or guard streams either.
fn populate_floor(
    seed: u64,
    floor: u32,
    map: &mut Map,
    player: Point,
) -> (Vec<GroundItem>, Vec<Monster>) {
    let biome = BiomeId::for_floor(floor);
    let placement = find_stairs(map)
        .and_then(|stairs| vault::place_vault(seed, floor, biome, map, player, stairs));

    let (loot, guards, vault_tiles) = match &placement {
        Some(placement) => (
            placement.loot.clone(),
            placement.guards.clone(),
            placement.tiles.clone(),
        ),
        None => (Vec::new(), Vec::new(), Vec::new()),
    };

    let mut ground = spawn::spawn_vault_loot(seed, floor, biome, &loot);
    let mut blocked = loot;
    blocked.extend(&guards);

    // Regular loot keeps clear of the whole prefab rectangle, not just its loot
    // and guard tiles, so nothing spills into the vault interior.
    let mut item_blocked = blocked.clone();
    item_blocked.extend(&vault_tiles);

    let items = spawn::spawn_items(seed, floor, biome, map, player, &item_blocked);
    blocked.extend(items.iter().map(|item| item.pos));
    ground.extend(items);

    let mut monsters = spawn_monsters(seed, floor, map, player, &blocked);
    monsters.extend(spawn_guards(seed, floor, biome, &guards));

    // Elites avoid every tile already taken by loot, items, guards, or other
    // monsters, plus the whole vault rectangle.
    let mut elite_blocked = blocked;
    elite_blocked.extend(vault_tiles);
    elite_blocked.extend(monsters.iter().map(|monster| monster.pos));

    monsters.extend(spawn_elite(seed, floor, biome, map, player, &elite_blocked));

    (ground, monsters)
}

/// Finds the downstairs tile, if the floor has one.
fn find_stairs(map: &Map) -> Option<Point> {
    let width = i32::from(map.width());
    let height = i32::from(map.height());

    (0..height)
        .flat_map(|y| (0..width).map(move |x| Point::new(x, y)))
        .find(|&point| map.get(point) == Some(Tile::StairsDown))
}

/// Places one monster on each vault guard tile.
///
/// Guards come from the biome's weighted pool with the same `min_floor` filter
/// as regular spawns, but use their own RNG stream.
fn spawn_guards(seed: u64, floor: u32, biome: BiomeId, positions: &[Point]) -> Vec<Monster> {
    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ VAULT_GUARD_SEED_SALT);

    positions
        .iter()
        .map(|&pos| Monster::new(pick_template(&mut rng, floor, biome), pos))
        .collect()
}

/// Adds the floor's boss or miniboss, if this floor has one.
///
/// Bosses are guaranteed on every floor divisible by [`BOSS_FLOOR_PERIOD`];
/// other floors from [`ELITE_MIN_FLOOR`] up roll a [`MINIBOSS_CHANCE_PERCENT`]
/// chance. The elite draws from its own stream (`floor_seed ^ BOSS_SEED_SALT`),
/// so it never shifts the regular spawn or the vault guards.
fn spawn_elite(
    seed: u64,
    floor: u32,
    biome: BiomeId,
    map: &Map,
    player: Point,
    blocked: &[Point],
) -> Vec<Monster> {
    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ BOSS_SEED_SALT);

    let (elite, min_distance) = if floor % BOSS_FLOOR_PERIOD == 0 {
        match pick_boss(floor) {
            Some(boss) => (boss, BOSS_MIN_DISTANCE),
            None => return Vec::new(),
        }
    } else if floor >= ELITE_MIN_FLOOR && rng.chance(MINIBOSS_CHANCE_PERCENT) {
        let pool: Vec<&'static content::MonsterTemplate> = content::biome(biome)
            .minibosses
            .iter()
            .filter_map(|id| content::monster(id))
            .collect();

        if pool.is_empty() {
            return Vec::new();
        }

        let index = rng.range(0, pool.len() as i32) as usize;
        (pool[index], MINIBOSS_MIN_DISTANCE)
    } else {
        return Vec::new();
    };

    let Some(pos) = pick_elite_tile(&mut rng, map, player, blocked, min_distance) else {
        return Vec::new();
    };

    vec![Monster::new(elite, pos)]
}

/// Returns every biome's boss in [`BiomeId::ALL`] order.
///
/// Validation guarantees that a declared boss exists and carries the `boss`
/// flag, so this only skips biomes without one.
fn boss_roster() -> Vec<&'static content::MonsterTemplate> {
    BiomeId::ALL
        .iter()
        .filter_map(|biome| {
            content::biome(*biome)
                .boss
                .as_deref()
                .and_then(content::monster)
        })
        .collect()
}

/// Picks the boss guarding `floor`, which must be a boss floor.
///
/// The rotation starts at the biome owning the first boss floor and then walks
/// [`BiomeId::ALL`], so every authored boss appears in turn. A strict
/// "biome of this floor" lookup would leave the crypt lich unreachable: the
/// two-floor biome cycle (1–2 crypts, 3–4 scorched, 5–6 forges, …) never
/// aligns the crypts with a multiple of three.
fn pick_boss(floor: u32) -> Option<&'static content::MonsterTemplate> {
    let roster = boss_roster();

    if roster.is_empty() {
        return None;
    }

    let first = BiomeId::ALL
        .iter()
        .position(|biome| *biome == BiomeId::for_floor(BOSS_FLOOR_PERIOD))
        .unwrap_or(0);
    let step = usize::try_from(floor / BOSS_FLOOR_PERIOD)
        .ok()?
        .saturating_sub(1);

    Some(roster[(first + step) % roster.len()])
}

/// Picks a free floor tile for an elite, preferring `min_distance` clearance.
///
/// Tiny maps fall back to [`BOSS_RELAXED_DISTANCE`]; a floor without any tile
/// that far from the start gets no elite at all.
fn pick_elite_tile(
    rng: &mut GameRng,
    map: &Map,
    player: Point,
    blocked: &[Point],
    min_distance: i32,
) -> Option<Point> {
    let mut preferred = Vec::new();
    let mut relaxed = Vec::new();

    for y in 0..i32::from(map.height()) {
        for x in 0..i32::from(map.width()) {
            let point = Point::new(x, y);

            // Plain floor already excludes the stairs and vault walls.
            if map.get(point) != Some(Tile::Floor) || point == player || blocked.contains(&point) {
                continue;
            }

            let distance = point.chebyshev(player);

            if distance >= min_distance {
                preferred.push(point);
            } else if distance >= BOSS_RELAXED_DISTANCE {
                relaxed.push(point);
            }
        }
    }

    let pool = if preferred.is_empty() {
        relaxed
    } else {
        preferred
    };

    if pool.is_empty() {
        return None;
    }

    let index = rng.range(0, pool.len() as i32) as usize;
    Some(pool[index])
}

/// Picks a free floor tile for a doom spawn, preferring `min_distance` away.
///
/// Tiny maps relax the clearance to [`DOOM_SPAWN_RELAXED_DISTANCE`]; a floor
/// without any tile that far from the player receives no doom spawn this turn.
fn pick_doom_tile(
    rng: &mut GameRng,
    map: &Map,
    player: Point,
    occupied: &[Point],
    min_distance: i32,
) -> Option<Point> {
    let mut preferred = Vec::new();
    let mut relaxed = Vec::new();

    for y in 0..i32::from(map.height()) {
        for x in 0..i32::from(map.width()) {
            let point = Point::new(x, y);

            // Plain floor already excludes the stairs and vault walls.
            if map.get(point) != Some(Tile::Floor) || point == player || occupied.contains(&point) {
                continue;
            }

            let distance = point.chebyshev(player);

            if distance >= min_distance {
                preferred.push(point);
            } else if distance >= DOOM_SPAWN_RELAXED_DISTANCE {
                relaxed.push(point);
            }
        }
    }

    let pool = if preferred.is_empty() {
        relaxed
    } else {
        preferred
    };

    if pool.is_empty() {
        return None;
    }

    let index = rng.range(0, pool.len() as i32) as usize;
    Some(pool[index])
}

/// Builds the monsters for `floor` from an independent spawn RNG stream.
///
/// Tiles in `blocked` (ground items) are skipped so loot and monsters never
/// share a starting tile.
fn spawn_monsters(
    seed: u64,
    floor: u32,
    map: &Map,
    player: Point,
    blocked: &[Point],
) -> Vec<Monster> {
    let count = (SPAWN_BASE + floor * SPAWN_PER_FLOOR).min(SPAWN_MAX) as usize;
    let mut rng = GameRng::new(procgen::floor_seed(seed, floor) ^ SPAWN_SEED_SALT);

    let mut strict = Vec::new();
    let mut relaxed = Vec::new();

    for y in 0..i32::from(map.height()) {
        for x in 0..i32::from(map.width()) {
            let point = Point::new(x, y);

            if !map.is_walkable(point)
                || point == player
                || map.get(point) == Some(Tile::StairsDown)
                || blocked.contains(&point)
            {
                continue;
            }

            relaxed.push(point);

            if point.chebyshev(player) >= SPAWN_MIN_DISTANCE {
                strict.push(point);
            }
        }
    }

    // Prefer tiles far from the player; tiny maps may have none, in which case
    // any free walkable tile keeps the floor populated.
    let mut pool = if strict.is_empty() { relaxed } else { strict };
    let mut monsters = Vec::new();

    while monsters.len() < count && !pool.is_empty() {
        let index = rng.range(0, pool.len() as i32) as usize;
        let pos = pool.swap_remove(index);
        monsters.push(Monster::new(
            pick_template(&mut rng, floor, BiomeId::for_floor(floor)),
            pos,
        ));
    }

    monsters
}

/// Picks a random monster template from the current biome's weighted pool.
///
/// Only entries whose `min_floor` is at most `floor` are eligible, so floor one
/// in the crypts can only roll rats and skeletons. Validation guarantees that
/// every pool entry references a real template and has a positive weight; the
/// fallback covers a pool that is somehow empty.
fn pick_template(
    rng: &mut GameRng,
    floor: u32,
    biome: BiomeId,
) -> &'static content::MonsterTemplate {
    let pool: Vec<(&'static content::MonsterTemplate, u32)> = content::biome(biome)
        .monsters
        .iter()
        .filter(|spawn| spawn.min_floor <= floor)
        .filter_map(|spawn| content::monster(&spawn.id).map(|template| (template, spawn.weight)))
        .collect();

    if pool.is_empty() {
        return &content::monsters().monsters[0];
    }

    let total: u32 = pool.iter().map(|(_, weight)| *weight).sum();

    if total == 0 {
        return pool[0].0;
    }

    let mut roll = rng.range(0, total as i32) as u32;

    for (template, weight) in &pool {
        if roll < *weight {
            return template;
        }

        roll -= *weight;
    }

    pool[pool.len() - 1].0
}

/// Assigns each potion and scroll template its run-wide disguise.
///
/// The appearance pools are shuffled with the run seed and handed out in
/// alphabetical template order, so the same seed always produces the same
/// disguises and different seeds usually differ.
fn build_disguises(seed: u64) -> BTreeMap<&'static str, &'static str> {
    let db = content::items();
    let mut rng = GameRng::new(seed ^ DISGUISE_SEED_SALT);
    let mut disguises = BTreeMap::new();

    assign_disguises(
        &mut rng,
        &db.potion_appearances,
        db.items
            .iter()
            .filter(|item| item.kind == content::ItemKind::Potion)
            .map(|item| item.id.as_str()),
        &mut disguises,
    );
    assign_disguises(
        &mut rng,
        &db.scroll_appearances,
        db.items
            .iter()
            .filter(|item| item.kind == content::ItemKind::Scroll)
            .map(|item| item.id.as_str()),
        &mut disguises,
    );

    disguises
}

/// Shuffles `appearances` and assigns them to the sorted template ids.
fn assign_disguises(
    rng: &mut GameRng,
    appearances: &'static [String],
    ids: impl Iterator<Item = &'static str>,
    disguises: &mut BTreeMap<&'static str, &'static str>,
) {
    let mut ids: Vec<&'static str> = ids.collect();
    ids.sort_unstable();

    let mut order: Vec<usize> = (0..appearances.len()).collect();
    shuffle(rng, &mut order);

    for (id, &appearance_index) in ids.iter().zip(order.iter()) {
        disguises.insert(*id, appearances[appearance_index].as_str());
    }
}

/// Fisher–Yates shuffle driven by [`GameRng`].
fn shuffle<T>(rng: &mut GameRng, items: &mut [T]) {
    for index in (1..items.len()).rev() {
        let swap_with = rng.range(0, (index + 1) as i32) as usize;
        items.swap(index, swap_with);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    use crate::sim::entity::AiState;
    use crate::sim::item::Slot;

    fn template(id: &str) -> &'static content::MonsterTemplate {
        content::monsters()
            .monsters
            .iter()
            .find(|monster| monster.id == id)
            .expect("template exists")
    }

    /// Builds a `size` × `size` room with solid walls and a floor interior.
    fn open_map(size: i32) -> Map {
        let mut map = Map::new(size as u16, size as u16, Tile::Wall);

        for y in 1..size - 1 {
            for x in 1..size - 1 {
                map.set(Point::new(x, y), Tile::Floor);
            }
        }

        map
    }

    fn world_from_map(map: Map, player: Point) -> World {
        let visibility_scratch = vec![false; usize::from(map.width()) * usize::from(map.height())];

        World {
            map,
            player: Player {
                pos: player,
                hp: PLAYER_MAX_HP,
                max_hp: PLAYER_MAX_HP,
                attack: PLAYER_ATTACK,
                defense: PLAYER_DEFENSE,
                inventory: Vec::new(),
                equipment: Equipment::default(),
                statuses: Vec::new(),
            },
            monsters: Vec::new(),
            ground: Vec::new(),
            disguises: build_disguises(42),
            identified: BTreeSet::new(),
            floor: 1,
            turn: 0,
            seed: 42,
            kills: 0,
            xp: 0,
            skills: Skills::new(),
            state: GameState::Playing,
            doom_turns: doom_for_floor(1),
            doom_started: false,
            doom_rng: doom_rng_for(42, 1),
            combat_rng: GameRng::new(42),
            visibility_scratch,
        }
    }

    /// Builds a tiny 5×5 room where `(2, 2)` is floor and walls surround it.
    fn room_world(player: Point, tile: Tile) -> World {
        let mut map = Map::new(5, 5, Tile::Wall);

        for y in 1..4 {
            for x in 1..4 {
                map.set(Point::new(x, y), Tile::Floor);
            }
        }

        map.set(player, tile);

        let mut world = world_from_map(map, player);
        world.turn = 10;
        world
    }

    fn spawn_spec(floor: u32) -> usize {
        (SPAWN_BASE + floor * SPAWN_PER_FLOOR).min(SPAWN_MAX) as usize
    }

    fn item_template(id: &str) -> &'static content::ItemTemplate {
        content::item(id).expect("item template exists")
    }

    /// Largest loot count across the vault catalogue (one vault per floor).
    fn vault_loot_max() -> usize {
        content::vaults()
            .vault
            .iter()
            .map(|vault| {
                vault
                    .layout
                    .iter()
                    .flat_map(|row| row.chars())
                    .filter(|&tile| tile == '$')
                    .count()
            })
            .max()
            .unwrap_or(0)
    }

    /// Largest guard count across the vault catalogue (one vault per floor).
    fn vault_guard_max() -> usize {
        content::vaults()
            .vault
            .iter()
            .map(|vault| {
                vault
                    .layout
                    .iter()
                    .flat_map(|row| row.chars())
                    .filter(|&tile| tile == 'g')
                    .count()
            })
            .max()
            .unwrap_or(0)
    }

    fn assert_valid_ground(world: &World) {
        let base = spawn::item_count(world.floor) as usize;

        // A floor can additionally hold one vault's loot on top of the regular
        // spawn, so exact equality only holds for vault-free floors.
        assert!(
            world.ground.len() >= base && world.ground.len() <= base + vault_loot_max(),
            "seed {} floor {} spawned {} items (base {base})",
            world.seed,
            world.floor,
            world.ground.len()
        );

        let mut seen = HashSet::new();

        for item in &world.ground {
            assert!(
                seen.insert(item.pos),
                "seed {} floor {}: duplicate item at {}",
                world.seed,
                world.floor,
                item.pos
            );
            assert_eq!(
                world.map.get(item.pos),
                Some(Tile::Floor),
                "seed {} floor {}: item not on plain floor at {}",
                world.seed,
                world.floor,
                item.pos
            );
            assert_ne!(item.pos, world.player.pos);
            // Regular spawns keep four tiles; vault loot keeps the vault's
            // three-tile clearance from the start.
            assert!(
                item.pos.chebyshev(world.player.pos) >= 3,
                "seed {} floor {}: item only {} away",
                world.seed,
                world.floor,
                item.pos.chebyshev(world.player.pos)
            );
            assert!(
                world.monster_at(item.pos).is_none(),
                "seed {} floor {}: monster spawned on an item",
                world.seed,
                world.floor
            );

            let template = item_template(item.template_id);
            assert!(
                template.min_floor <= world.floor,
                "seed {} floor {}: item `{}` requires floor {}",
                world.seed,
                world.floor,
                template.id,
                template.min_floor
            );
            assert!(
                template.biomes.is_empty()
                    || template.biomes.iter().any(|id| id == world.biome().id()),
                "seed {} floor {}: item `{}` does not belong to biome `{}`",
                world.seed,
                world.floor,
                template.id,
                world.biome().id()
            );
        }
    }

    fn assert_valid_spawn(world: &World) {
        let base = spawn_spec(world.floor);

        // One vault can add a guard and one elite (boss or miniboss) can join
        // the regular spawn.
        assert!(
            world.monsters.len() >= base && world.monsters.len() <= base + vault_guard_max() + 1,
            "seed {} floor {} spawned {} monsters (base {base})",
            world.seed,
            world.floor,
            world.monsters.len()
        );
        assert!(world.monsters.len() <= SPAWN_MAX as usize + vault_guard_max() + 1);

        let mut seen = HashSet::new();

        for monster in &world.monsters {
            assert!(
                seen.insert(monster.pos),
                "seed {} floor {}: duplicate monster at {}",
                world.seed,
                world.floor,
                monster.pos
            );
            assert!(
                world.map.is_walkable(monster.pos),
                "seed {} floor {}: monster on a wall at {}",
                world.seed,
                world.floor,
                monster.pos
            );
            assert_ne!(monster.pos, world.player.pos);
            assert_ne!(
                world.map.get(monster.pos),
                Some(Tile::StairsDown),
                "monster spawned on the stairs"
            );
            assert!(
                world.ground.iter().all(|item| item.pos != monster.pos),
                "seed {} floor {}: monster and item share {}",
                world.seed,
                world.floor,
                monster.pos
            );
            assert_eq!(monster.hp, monster.template.hp);
            assert_eq!(monster.state, AiState::Asleep);

            if monster.template.boss || monster.template.miniboss {
                let declared = if monster.template.boss {
                    boss_roster()
                        .iter()
                        .any(|boss| boss.id == monster.template.id)
                } else {
                    content::biome(world.biome())
                        .minibosses
                        .iter()
                        .any(|id| id == &monster.template.id)
                };

                assert!(
                    declared,
                    "seed {} floor {}: elite `{}` is not declared by the content",
                    world.seed, world.floor, monster.template.id
                );
                assert!(
                    !monster.template.boss || world.floor % BOSS_FLOOR_PERIOD == 0,
                    "seed {} floor {}: a boss spawned off its boss floor",
                    world.seed,
                    world.floor
                );
                // Bosses keep twelve tiles, minibosses ten; tiny maps relax to
                // the shared fallback distance.
                assert!(
                    monster.pos.chebyshev(world.player.pos) >= BOSS_RELAXED_DISTANCE,
                    "seed {} floor {}: elite `{}` only {} away",
                    world.seed,
                    world.floor,
                    monster.template.id,
                    monster.pos.chebyshev(world.player.pos)
                );
            } else {
                // Regular spawns keep ten tiles; vault guards keep the vault's
                // three-tile clearance from the start.
                assert!(
                    monster.pos.chebyshev(world.player.pos) >= 3,
                    "seed {} floor {}: monster only {} away",
                    world.seed,
                    world.floor,
                    monster.pos.chebyshev(world.player.pos)
                );
                assert!(
                    content::biome(world.biome()).monsters.iter().any(|spawn| {
                        spawn.id == monster.template.id && spawn.min_floor <= world.floor
                    }),
                    "seed {} floor {}: monster `{}` is outside the `{}` pool",
                    world.seed,
                    world.floor,
                    monster.template.id,
                    world.biome().id()
                );
            }
        }
    }

    #[test]
    fn blocked_move_into_wall_keeps_position_and_turn() {
        let mut world = room_world(Point::new(3, 3), Tile::Floor);

        assert!(!world.try_move(1, 1));
        assert_eq!(world.player.pos, Point::new(3, 3));
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn moving_onto_floor_advances_the_turn() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        assert!(world.try_move(1, 0));
        assert_eq!(world.player.pos, Point::new(3, 2));
        assert_eq!(world.turn, 11);
    }

    #[test]
    fn blocked_move_emits_a_blocked_event() {
        let mut world = room_world(Point::new(1, 1), Tile::Floor);
        let events = world.step(Action::Move { dx: -1, dy: 0 });

        assert_eq!(events, vec![Event::Blocked]);
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn moving_out_of_bounds_fails() {
        let mut world = room_world(Point::new(1, 1), Tile::Floor);

        assert!(!world.try_move(-1, 0));
        assert_eq!(world.player.pos, Point::new(1, 1));
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn waiting_advances_the_turn_without_moving() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        world.wait();

        assert_eq!(world.player.pos, Point::new(2, 2));
        assert_eq!(world.turn, 11);
    }

    #[test]
    fn descending_off_stairs_fails() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        assert!(!world.descend());
        assert_eq!(world.floor, 1);
        assert_eq!(world.turn, 10);
    }

    #[test]
    fn descending_on_stairs_generates_the_next_floor() {
        let mut world = room_world(Point::new(2, 2), Tile::StairsDown);
        let old_tiles = world.map.tiles().to_vec();

        assert!(world.descend());

        assert_eq!(world.floor, 2);
        assert_eq!(world.turn, 11);
        assert_ne!(world.map.tiles(), old_tiles);
        assert_eq!(world.map.get(world.player.pos), Some(Tile::Floor));
        assert!(world.map.is_visible(world.player.pos));
    }

    #[test]
    fn a_new_world_is_seeded_and_has_fov() {
        let world = World::new(123);

        assert_eq!(world.seed, 123);
        assert_eq!(world.floor, 1);
        assert_eq!(world.turn, 0);
        assert_eq!(world.kills, 0);
        assert_eq!(world.player.hp, PLAYER_MAX_HP);
        assert_eq!(world.map.get(world.player.pos), Some(Tile::Floor));
        assert!(world.map.is_visible(world.player.pos));
    }

    #[test]
    fn doom_clock_grows_with_depth() {
        assert_eq!(doom_for_floor(1), 280);
        assert_eq!(doom_for_floor(2), 320);
        assert!(doom_for_floor(10) > doom_for_floor(1));
    }

    #[test]
    fn doom_clock_counts_down_and_announces_once() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);
        world.doom_turns = 2;
        world.doom_started = false;

        let first = world.step(Action::Wait);
        assert_eq!(world.doom_turns, 1);
        assert!(!world.doom_started);
        assert!(!first.contains(&Event::DoomStarted));

        let second = world.step(Action::Wait);
        assert_eq!(world.doom_turns, 0);
        assert!(world.doom_started);
        assert_eq!(
            second
                .iter()
                .filter(|event| **event == Event::DoomStarted)
                .count(),
            1,
            "the doom must be announced exactly once: {second:?}"
        );

        let third = world.step(Action::Wait);
        assert!(
            !third.contains(&Event::DoomStarted),
            "the doom must not be announced twice: {third:?}"
        );
    }

    #[test]
    fn doom_spawns_a_monster_every_interval_after_the_clock_runs_out() {
        let mut world = world_from_map(open_map(40), Point::new(2, 2));
        world.turn = 24;
        world.doom_turns = 1;
        world.doom_started = false;

        let events = world.step(Action::Wait);

        assert_eq!(world.turn, 25);
        assert_eq!(world.doom_turns, 0);
        assert!(world.doom_started);
        assert!(events.contains(&Event::DoomStarted));

        let spawned = events
            .iter()
            .find_map(|event| match event {
                Event::DoomSpawn { monster } => Some(*monster),
                _ => None,
            })
            .expect("the doom clock must summon a monster");

        assert_eq!(world.monsters.len(), 1);
        assert_eq!(world.monsters[0].name(), spawned);
        assert_eq!(world.monsters[0].state, AiState::Chase);
        assert_eq!(world.monsters[0].target, Some(world.player.pos));
        assert!(!world.monsters[0].template.boss);
        assert!(!world.monsters[0].template.miniboss);
        assert_eq!(world.map.get(world.monsters[0].pos), Some(Tile::Floor));
        // The summoned monster chases on the very same turn, so it may already
        // be one step closer than the spawn clearance.
        assert!(
            world.monsters[0].pos.chebyshev(world.player.pos) >= DOOM_SPAWN_MIN_DISTANCE - 1,
            "doom spawn was only {} away",
            world.monsters[0].pos.chebyshev(world.player.pos)
        );

        // Off-interval turns add nothing.
        let quiet = world.step(Action::Wait);
        assert_eq!(world.turn, 26);
        assert!(
            !quiet
                .iter()
                .any(|event| matches!(event, Event::DoomSpawn { .. }))
        );
        assert_eq!(world.monsters.len(), 1);

        // The next interval brings another one.
        for _ in 0..24 {
            world.step(Action::Wait);
        }

        assert_eq!(world.turn, 50);
        assert_eq!(world.monsters.len(), 2);
    }

    #[test]
    fn doom_spawns_avoid_occupied_tiles_and_keep_clearance() {
        let map = open_map(30);
        let player = Point::new(2, 2);
        let occupied = [Point::new(12, 2), Point::new(2, 12)];

        let first = pick_doom_tile(
            &mut GameRng::new(1),
            &map,
            player,
            &occupied,
            DOOM_SPAWN_MIN_DISTANCE,
        )
        .expect("a free tile far enough away exists");
        let second = pick_doom_tile(
            &mut GameRng::new(1),
            &map,
            player,
            &occupied,
            DOOM_SPAWN_MIN_DISTANCE,
        )
        .expect("a free tile far enough away exists");

        assert_eq!(first, second, "doom placement must be deterministic");
        assert_eq!(map.get(first), Some(Tile::Floor));
        assert_ne!(first, player);
        assert!(!occupied.contains(&first));
        assert!(first.chebyshev(player) >= DOOM_SPAWN_MIN_DISTANCE);

        // A tiny map relaxes the clearance instead of giving up entirely.
        let tiny = open_map(12);
        let relaxed = pick_doom_tile(
            &mut GameRng::new(3),
            &tiny,
            Point::new(1, 1),
            &[],
            DOOM_SPAWN_MIN_DISTANCE,
        )
        .expect("a relaxed tile exists");

        assert!(relaxed.chebyshev(Point::new(1, 1)) >= DOOM_SPAWN_RELAXED_DISTANCE);
        assert!(relaxed.chebyshev(Point::new(1, 1)) < DOOM_SPAWN_MIN_DISTANCE);
    }

    #[test]
    fn doom_monsters_chase_the_player() {
        let mut world = world_from_map(open_map(40), Point::new(2, 2));
        world.turn = 24;
        world.doom_turns = 1;
        world.doom_started = false;

        let events = world.step(Action::Wait);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::DoomSpawn { .. })),
            "the doom clock must summon a monster"
        );

        let monster = world.monsters.first().expect("doom monster");
        assert_eq!(monster.state, AiState::Chase);
        assert_eq!(monster.target, Some(world.player.pos));

        let initial = monster.pos.chebyshev(world.player.pos);
        let mut previous = initial;

        // The player only waits, so every reduction in distance comes from the
        // monster's own chase.
        for _ in 0..40 {
            world.step(Action::Wait);

            let monster = world.monsters.first().expect("doom monster stays alive");
            let distance = monster.pos.chebyshev(world.player.pos);

            assert!(
                distance <= previous,
                "doom monster backed off from {previous} to {distance}"
            );
            previous = distance;

            if distance <= 1 {
                break;
            }
        }

        assert!(
            previous < initial,
            "doom monster never closed the distance (still {previous} of {initial})"
        );
    }

    #[test]
    fn doom_spawns_are_deterministic_per_seed() {
        let build = || {
            let mut world = World::new(11);
            world.turn = 24;
            world.doom_turns = 1;
            world.doom_started = false;
            world
        };
        let mut first = build();
        let mut second = build();

        for _ in 0..30 {
            assert_eq!(first.step(Action::Wait), second.step(Action::Wait));
        }

        let first_positions: Vec<Point> =
            first.monsters.iter().map(|monster| monster.pos).collect();
        let second_positions: Vec<Point> =
            second.monsters.iter().map(|monster| monster.pos).collect();

        assert_eq!(first_positions, second_positions);
        assert!(first_positions.len() > spawn_spec(1));
    }

    #[test]
    fn free_actions_and_dead_players_do_not_tick_the_doom_clock() {
        let mut world = room_world(Point::new(2, 2), Tile::Floor);
        world.player.inventory.push(InvItem {
            template_id: "potion_healing",
        });
        let before = world.doom_turns;

        let events = world.step(Action::Drop(0));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::ItemDropped { .. }))
        );
        assert_eq!(
            world.doom_turns, before,
            "a free action must not tick the doom"
        );

        world.state = GameState::Dead {
            cause: Cause::Monster("Ghul"),
        };
        let events = world.step(Action::Wait);

        assert!(events.is_empty());
        assert_eq!(world.doom_turns, before);
    }

    #[test]
    fn descending_resets_the_doom_clock() {
        let mut world = room_world(Point::new(2, 2), Tile::StairsDown);
        world.doom_turns = 5;
        world.doom_started = true;

        assert!(world.descend());

        assert_eq!(world.floor, 2);
        assert_eq!(world.doom_turns, doom_for_floor(2));
        assert!(!world.doom_started);
    }

    #[test]
    fn meta_bonuses_raise_the_starting_stats() {
        let bonuses = Bonuses {
            max_hp: 5,
            attack: 1,
            defense: 2,
        };
        let world = World::new_with(123, &BTreeSet::new(), bonuses);

        assert_eq!(world.player.max_hp, PLAYER_MAX_HP + 5);
        assert_eq!(world.player.hp, world.player.max_hp);
        assert_eq!(world.player.attack, PLAYER_ATTACK + 1);
        assert_eq!(world.player.defense, PLAYER_DEFENSE + 2);
    }

    #[test]
    fn new_known_matches_new_with_default_bonuses() {
        let known = BTreeSet::new();
        let plain = World::new_known(55, &known);
        let defaulted = World::new_with(55, &known, Bonuses::default());

        assert_eq!(plain.player, defaulted.player);
        assert_eq!(plain.monsters.len(), defaulted.monsters.len());
        assert_eq!(plain.map.tiles(), defaulted.map.tiles());
    }

    #[test]
    fn bumping_into_a_monster_attacks_without_moving() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let mut rat = Monster::new(template("rat"), Point::new(3, 2));
        rat.hp = 20;
        world.monsters.push(rat);

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        assert_eq!(world.player.pos, Point::new(2, 2));
        assert_eq!(world.turn, 1);
        assert!(world.monsters[0].hp < 20);
        assert_eq!(
            world.skills.xp[SkillId::Stealth.index()],
            0,
            "a bump attack is not a move and must not train Stealth"
        );

        let hit = events
            .iter()
            .find(|event| matches!(event, Event::PlayerHit { .. }))
            .expect("player attack event");

        match hit {
            Event::PlayerHit {
                monster, damage, ..
            } => {
                assert_eq!(*monster, "Szczur");
                assert!(*damage >= 1 && *damage <= 20);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn killing_a_monster_removes_it_and_awards_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let mut rat = Monster::new(template("rat"), Point::new(3, 2));
        rat.hp = 1;
        world.monsters.push(rat);

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        assert!(world.monsters.is_empty());
        assert_eq!(world.kills, 1);
        assert_eq!(world.xp, template("rat").xp);
        assert!(events.iter().any(
            |event| matches!(event, Event::MonsterKilled { monster, .. } if *monster == "Szczur")
        ));
    }

    #[test]
    fn adjacent_monsters_attack_the_player() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world
            .monsters
            .push(Monster::new(template("skeleton"), Point::new(3, 2)));

        let events = world.step(Action::Wait);

        assert!(world.player.hp < PLAYER_MAX_HP);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::MonsterHit { damage, .. } if *damage >= 1))
        );
    }

    #[test]
    fn player_death_ends_the_run_and_freezes_turns() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.hp = 1;
        world
            .monsters
            .push(Monster::new(template("cultist"), Point::new(3, 2)));

        let events = world.step(Action::Wait);

        assert_eq!(
            world.state,
            GameState::Dead {
                cause: Cause::Monster("Kultysta")
            }
        );
        assert!(
            events.iter().any(
                |event| matches!(event, Event::PlayerDied { killer } if *killer == "Kultysta")
            )
        );

        let turn = world.turn;
        let after = world.step(Action::Wait);

        assert!(after.is_empty());
        assert_eq!(world.turn, turn);
        assert!(world.is_dead());
    }

    #[test]
    fn spawning_is_deterministic_per_seed_and_floor() {
        let first = World::new(77);
        let second = World::new(77);

        assert_eq!(first.monsters.len(), second.monsters.len());

        for (a, b) in first.monsters.iter().zip(&second.monsters) {
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.template.id, b.template.id);
        }
    }

    #[test]
    fn floor_one_spawns_only_rats_and_skeletons() {
        for seed in 0..50 {
            let world = World::new(seed);

            assert_valid_spawn(&world);

            for monster in &world.monsters {
                assert!(
                    matches!(monster.template.id.as_str(), "rat" | "skeleton"),
                    "seed {seed}: unexpected floor-one monster `{}`",
                    monster.template.id
                );
            }
        }
    }

    #[test]
    fn floor_two_crypts_add_deeper_species() {
        let mut saw_deeper = false;

        for seed in 0..50 {
            let mut world = World::new(seed);
            world.load_floor(2);
            assert_valid_spawn(&world);

            if world
                .monsters
                .iter()
                .any(|monster| matches!(monster.template.id.as_str(), "ghoul" | "cultist"))
            {
                saw_deeper = true;
            }
        }

        assert!(
            saw_deeper,
            "crypts never used a deeper species across 50 seeds"
        );
    }

    #[test]
    fn biome_pools_follow_the_floor() {
        assert_eq!(World::new(1).biome(), BiomeId::Crypts);

        for seed in 0..50 {
            let mut world = World::new(seed);
            world.load_floor(3);

            assert_eq!(world.biome(), BiomeId::Scorched);
            assert_valid_spawn(&world);

            for monster in world
                .monsters
                .iter()
                .filter(|monster| !monster.template.boss && !monster.template.miniboss)
            {
                assert!(
                    matches!(monster.template.id.as_str(), "hound" | "cultist" | "ghoul"),
                    "seed {seed}: scorched floor spawned `{}`",
                    monster.template.id
                );
            }
        }

        let mut saw_golem = false;

        for seed in 0..50 {
            let mut world = World::new(seed);
            world.load_floor(5);

            assert_eq!(world.biome(), BiomeId::Forges);
            assert_valid_spawn(&world);

            for monster in world
                .monsters
                .iter()
                .filter(|monster| !monster.template.boss && !monster.template.miniboss)
            {
                assert!(
                    matches!(monster.template.id.as_str(), "golem" | "skeleton" | "hound"),
                    "seed {seed}: forge floor spawned `{}`",
                    monster.template.id
                );
                saw_golem |= monster.template.id == "golem";
            }
        }

        assert!(saw_golem, "forge floors never spawned a golem");
    }

    #[test]
    fn spawn_pools_are_deterministic_per_biome_and_floor() {
        for floor in [1, 2, 3, 4, 5, 6, 7] {
            let mut first = World::new(2024);
            let mut second = World::new(2024);

            first.load_floor(floor);
            second.load_floor(floor);

            assert_eq!(first.biome(), second.biome());
            assert_eq!(first.monsters.len(), second.monsters.len());

            for (a, b) in first.monsters.iter().zip(&second.monsters) {
                assert_eq!(a.pos, b.pos);
                assert_eq!(a.template.id, b.template.id);
                assert_eq!(a.hp, b.hp);
            }
        }
    }

    #[test]
    fn descending_replaces_monsters_and_advances_the_floor() {
        let mut world = World::new(31);
        let stairs = (0..i32::from(world.map.height()))
            .flat_map(|y| (0..i32::from(world.map.width())).map(move |x| Point::new(x, y)))
            .find(|&point| world.map.get(point) == Some(Tile::StairsDown))
            .expect("floor has stairs");

        world.player.pos = stairs;
        let old_count = world.monsters.len();
        let events = world.step(Action::Descend);

        assert_eq!(world.floor, 2);
        assert_eq!(world.turn, 1);
        assert_ne!(old_count, world.monsters.len());
        assert!(world.monsters.len() >= spawn_spec(2));
        assert!(events.contains(&Event::Descended { floor: 2 }));
        assert_valid_spawn(&world);
    }

    #[test]
    fn thousand_seeds_spawn_valid_monsters_on_six_floors() {
        for seed in 0..1000 {
            let mut world = World::new(seed);

            assert_valid_spawn(&world);

            for floor in 2..=6 {
                world.load_floor(floor);
                assert_valid_spawn(&world);
            }
        }
    }

    #[test]
    fn some_floors_get_extra_vault_loot_and_guards() {
        let mut saw_extra_loot = false;
        let mut saw_guard = false;

        for seed in 0..100 {
            let mut world = World::new(seed);
            world.load_floor(5);

            let regular = world
                .monsters
                .iter()
                .filter(|monster| !monster.template.boss && !monster.template.miniboss)
                .count();

            saw_extra_loot |= world.ground.len() > spawn::item_count(5) as usize;
            saw_guard |= regular > spawn_spec(5);
        }

        assert!(saw_extra_loot, "no forge floor received vault loot");
        assert!(saw_guard, "no forge floor received a vault guard");
    }

    #[test]
    fn regular_items_never_land_on_vault_tiles() {
        let mut saw_vault = false;
        let mut saw_loot = false;

        for seed in 0..100 {
            let mut world = World::new(seed);

            for floor in 2..=6 {
                world.load_floor(floor);

                // Reproduce the vault placement on a fresh copy of the same
                // floor, so the test can name every prefab tile.
                let mut generated = procgen::generate(seed, floor);
                let stairs = find_stairs(&generated.map).expect("floor has stairs");
                let Some(placement) = vault::place_vault(
                    seed,
                    floor,
                    BiomeId::for_floor(floor),
                    &mut generated.map,
                    generated.player_start,
                    stairs,
                ) else {
                    continue;
                };

                saw_vault = true;

                for item in &world.ground {
                    if placement.tiles.contains(&item.pos) {
                        assert!(
                            placement.loot.contains(&item.pos),
                            "seed {seed} floor {floor}: regular item `{}` stands on a vault tile {}",
                            item.template_id,
                            item.pos
                        );
                    }
                }

                let vault_items = world
                    .ground
                    .iter()
                    .filter(|item| placement.tiles.contains(&item.pos))
                    .count();

                assert_eq!(
                    vault_items,
                    placement.loot.len(),
                    "seed {seed} floor {floor}: vault holds regular loot"
                );

                for loot in &placement.loot {
                    assert!(
                        world.ground.iter().any(|item| item.pos == *loot),
                        "seed {seed} floor {floor}: vault loot at {loot} disappeared"
                    );
                    saw_loot = true;
                }
            }
        }

        assert!(saw_vault, "no seed placed a vault");
        assert!(saw_loot, "vaults never carried loot");
    }

    #[test]
    fn bosses_spawn_on_every_third_floor_with_rotating_identities() {
        // Floor three starts the rotation with the scorched boss, floor six has
        // the forge titan, and floor nine the crypt lich.
        let expected = ["ash_wyrm", "forge_titan", "crypt_lich"];

        for seed in 0..50 {
            let mut world = World::new(seed);

            for (index, floor) in [3u32, 6, 9].into_iter().enumerate() {
                world.load_floor(floor);
                let bosses: Vec<&Monster> = world
                    .monsters
                    .iter()
                    .filter(|monster| monster.template.boss)
                    .collect();

                assert_eq!(
                    bosses.len(),
                    1,
                    "seed {seed} floor {floor}: expected exactly one boss"
                );

                let boss = bosses[0];
                assert_eq!(
                    boss.template.id, expected[index],
                    "seed {seed} floor {floor}: unexpected boss"
                );
                assert_eq!(boss.template.flee_hp_percent, 0);
                assert_eq!(boss.hp, boss.template.hp);
                assert!(
                    boss.pos.chebyshev(world.player.pos) >= BOSS_MIN_DISTANCE,
                    "seed {seed} floor {floor}: boss only {} away",
                    boss.pos.chebyshev(world.player.pos)
                );
                assert_valid_spawn(&world);
            }
        }
    }

    #[test]
    fn floors_one_and_two_never_host_a_boss() {
        for seed in 0..100 {
            let mut world = World::new(seed);
            assert!(
                world.monsters.iter().all(|monster| !monster.template.boss),
                "seed {seed}: floor one spawned a boss"
            );

            world.load_floor(2);
            assert!(
                world.monsters.iter().all(|monster| !monster.template.boss),
                "seed {seed}: floor two spawned a boss"
            );
        }
    }

    #[test]
    fn some_floors_get_a_miniboss_and_some_do_not() {
        let mut with = 0;
        let mut without = 0;

        for seed in 0..100 {
            let mut world = World::new(seed);
            world.load_floor(2);

            let minibosses: Vec<&Monster> = world
                .monsters
                .iter()
                .filter(|monster| monster.template.miniboss)
                .collect();

            for miniboss in &minibosses {
                assert!(
                    content::biome(world.biome())
                        .minibosses
                        .iter()
                        .any(|id| id == &miniboss.template.id),
                    "seed {seed}: miniboss `{}` is not declared by the crypts",
                    miniboss.template.id
                );
                assert!(
                    miniboss.pos.chebyshev(world.player.pos) >= MINIBOSS_MIN_DISTANCE,
                    "seed {seed}: miniboss only {} away",
                    miniboss.pos.chebyshev(world.player.pos)
                );
            }

            if minibosses.is_empty() {
                without += 1;
            } else {
                with += 1;
            }
        }

        assert!(with > 0, "no crypts floor spawned a miniboss");
        assert!(without > 0, "every crypts floor spawned a miniboss");
    }

    #[test]
    fn miniboss_rate_stays_near_fifteen_percent() {
        // Floors 2 and 4 are miniboss-eligible and are not boss floors. The
        // elite spawner is exercised directly on a fixed open map so the roll,
        // not procgen cost, drives the sample.
        let map = open_map(40);
        let player = Point::new(2, 2);
        let mut eligible = 0u32;
        let mut with_miniboss = 0u32;

        for seed in 0..1000 {
            for floor in [2u32, 4] {
                eligible += 1;

                let elite = spawn_elite(seed, floor, BiomeId::for_floor(floor), &map, player, &[]);

                if elite.iter().any(|monster| monster.template.miniboss) {
                    with_miniboss += 1;
                }
            }
        }

        let percent = f64::from(with_miniboss) * 100.0 / f64::from(eligible);

        assert!(
            (8.0..=22.0).contains(&percent),
            "miniboss rate was {percent:.1}% ({with_miniboss}/{eligible})"
        );
    }

    #[test]
    fn elite_tiles_respect_blocked_cells_and_clearance() {
        let map = open_map(40);
        let player = Point::new(2, 2);
        let blocked = vec![Point::new(39, 39), Point::new(38, 38)];

        for _ in 0..10 {
            let pos = pick_elite_tile(&mut GameRng::new(11), &map, player, &blocked, 20)
                .expect("a tile far enough away exists");

            assert_eq!(map.get(pos), Some(Tile::Floor));
            assert_ne!(pos, player);
            assert!(!blocked.contains(&pos));
            assert!(pos.chebyshev(player) >= 20);
        }
    }

    #[test]
    fn tiny_maps_relax_the_elite_clearance() {
        // Interior spans 1..=10, so the best clearance from (1, 1) is nine.
        let map = open_map(12);
        let player = Point::new(1, 1);
        let pos = pick_elite_tile(&mut GameRng::new(3), &map, player, &[], BOSS_MIN_DISTANCE)
            .expect("a relaxed tile exists");

        assert!(pos.chebyshev(player) >= BOSS_RELAXED_DISTANCE);
        assert!(pos.chebyshev(player) < BOSS_MIN_DISTANCE);
    }

    #[test]
    fn thousand_seeds_spawn_valid_elites_on_nine_floors() {
        for seed in 0..1000 {
            let mut world = World::new(seed);

            for floor in 1..=9 {
                if floor > 1 {
                    world.load_floor(floor);
                }

                assert_valid_spawn(&world);

                let bosses = world
                    .monsters
                    .iter()
                    .filter(|monster| monster.template.boss)
                    .count();
                let minibosses = world
                    .monsters
                    .iter()
                    .filter(|monster| monster.template.miniboss)
                    .count();

                if floor % 3 == 0 {
                    assert_eq!(bosses, 1, "seed {seed} floor {floor}");
                } else {
                    assert_eq!(bosses, 0, "seed {seed} floor {floor}");
                }

                assert!(minibosses <= 1, "seed {seed} floor {floor}");
                assert!(
                    floor >= 2 || minibosses == 0,
                    "seed {seed} floor one spawned a miniboss"
                );
            }
        }
    }

    #[test]
    fn thousand_seeds_spawn_valid_items_on_six_floors() {
        for seed in 0..1000 {
            let mut world = World::new(seed);

            assert_valid_ground(&world);

            for floor in 2..=6 {
                world.load_floor(floor);
                assert_valid_ground(&world);
            }
        }
    }

    #[test]
    fn floor_one_never_spawns_deep_items() {
        let deep = ["war_axe", "chain_mail", "ring_protection", "amulet_health"];

        for seed in 0..100 {
            let world = World::new(seed);

            for item in &world.ground {
                assert!(
                    !deep.contains(&item.template_id),
                    "seed {seed}: floor one spawned `{}`",
                    item.template_id
                );
            }
        }
    }

    #[test]
    fn item_spawn_is_deterministic_per_seed_and_floor() {
        for seed in [0, 7, 42, 1234] {
            let first = World::new(seed);
            let second = World::new(seed);

            assert_eq!(first.ground, second.ground);

            let mut first = first;
            let mut second = second;

            for floor in 2..=6 {
                first.load_floor(floor);
                second.load_floor(floor);

                assert_eq!(first.ground, second.ground);
            }
        }
    }

    #[test]
    fn pickup_moves_a_ground_item_into_the_inventory() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.ground.push(GroundItem {
            pos: world.player.pos,
            template_id: "rusty_sword",
        });

        let events = world.step(Action::Pickup);

        assert_eq!(world.turn, 1);
        assert_eq!(world.player.inventory.len(), 1);
        assert_eq!(world.player.inventory[0].template_id, "rusty_sword");
        assert!(world.ground.is_empty());
        assert!(
            events.iter().any(|event| matches!(
                event,
                Event::ItemPicked { display_name } if display_name == "Rdzawy miecz"
            )),
            "events were {events:?}"
        );
    }

    #[test]
    fn pickup_without_a_ground_item_costs_nothing() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let turn = world.turn;

        let events = world.step(Action::Pickup);

        assert_eq!(events, vec![Event::NothingHere]);
        assert_eq!(world.turn, turn);
        assert!(world.player.inventory.is_empty());
    }

    #[test]
    fn pickup_into_a_full_inventory_reports_it() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));

        for _ in 0..INVENTORY_MAX {
            world.player.inventory.push(InvItem {
                template_id: "rusty_sword",
            });
        }

        world.ground.push(GroundItem {
            pos: world.player.pos,
            template_id: "potion_healing",
        });
        let turn = world.turn;

        let events = world.step(Action::Pickup);

        assert_eq!(events, vec![Event::InventoryFull]);
        assert_eq!(world.turn, turn);
        assert_eq!(world.player.inventory.len(), INVENTORY_MAX);
        assert_eq!(world.ground.len(), 1);
    }

    #[test]
    fn equipping_a_weapon_raises_the_attack_total() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let base = world.player.attack_total();
        world.player.inventory.push(InvItem {
            template_id: "rusty_sword",
        });

        let events = world.step(Action::Equip(0));

        assert_eq!(world.player.attack_total(), base + 1);
        assert_eq!(world.turn, 1);
        assert!(world.player.inventory.is_empty());
        assert!(events.iter().any(|event| matches!(
            event,
            Event::ItemEquipped { display_name, slot, cursed }
                if display_name == "Rdzawy miecz" && *slot == Slot::Weapon && !cursed
        )));
    }

    #[test]
    fn armor_ring_and_amulet_update_the_totals() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let base_defense = world.player.defense_total();

        world.player.inventory.push(InvItem {
            template_id: "leather_armor",
        });
        world.step(Action::Equip(0));
        assert_eq!(world.player.defense_total(), base_defense + 1);

        world.player.inventory.push(InvItem {
            template_id: "ring_protection",
        });
        world.step(Action::Equip(0));
        assert_eq!(world.player.defense_total(), base_defense + 3);

        world.player.inventory.push(InvItem {
            template_id: "amulet_health",
        });
        world.step(Action::Equip(0));
        assert_eq!(world.player.max_hp_total(), world.player.max_hp + 10);
        assert!(world.player.hp <= world.player.max_hp_total());
    }

    #[test]
    fn swapping_a_weapon_keeps_the_inventory_length() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world
            .player
            .equipment
            .set(Slot::Weapon, Some("rusty_sword"));
        world.player.inventory.push(InvItem {
            template_id: "war_axe",
        });
        let length = world.player.inventory.len();

        world.step(Action::Equip(0));

        assert_eq!(world.player.inventory.len(), length);
        assert_eq!(world.player.equipment.get(Slot::Weapon), Some("war_axe"));
        assert_eq!(world.player.inventory[0].template_id, "rusty_sword");
    }

    #[test]
    fn cursed_gear_applies_its_tradeoff_and_clamps_hp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let base_attack = world.player.attack_total();
        let base_defense = world.player.defense_total();

        world.player.inventory.push(InvItem {
            template_id: "cursed_blade",
        });
        let events = world.step(Action::Equip(0));

        assert_eq!(world.player.attack_total(), base_attack + 3);
        assert_eq!(world.player.defense_total(), base_defense - 2);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::ItemEquipped { cursed: true, .. }))
        );

        // The ash armour trades maximum hit points for defense.
        world.player.inventory.push(InvItem {
            template_id: "ash_armor",
        });
        world.step(Action::Equip(0));

        assert_eq!(world.player.defense_total(), base_defense);
        assert_eq!(world.player.max_hp_total(), world.player.max_hp - 5);
        assert!(world.player.hp <= world.player.max_hp_total());

        // Removing it raises the cap without magically healing the hero.
        let hp = world.player.hp;
        world.step(Action::Unequip(Slot::Armor));

        assert_eq!(world.player.max_hp_total(), world.player.max_hp);
        assert_eq!(world.player.hp, hp);
    }

    #[test]
    fn a_cursed_pickup_and_equip_do_not_corrupt_the_run() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.ground.push(GroundItem {
            pos: world.player.pos,
            template_id: "greed_ring",
        });

        let picked = world.step(Action::Pickup);

        assert!(
            picked
                .iter()
                .any(|event| matches!(event, Event::ItemPicked { .. }))
        );
        assert_eq!(world.player.inventory.len(), 1);

        let base_attack = world.player.attack_total();
        let equipped = world.step(Action::Equip(0));

        assert_eq!(world.player.attack_total(), base_attack + 2);
        assert!(equipped.iter().any(|event| matches!(
            event,
            Event::ItemEquipped {
                cursed: true,
                slot: Slot::Ring,
                ..
            }
        )));
        assert!(world.ground.is_empty());
    }

    #[test]
    fn using_a_potion_heals_consumes_it_and_identifies_it() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.hp = 10;
        world.player.inventory.push(InvItem {
            template_id: "potion_healing",
        });
        let appearance = world.disguises["potion_healing"].to_owned();

        assert_eq!(world.display_name("potion_healing"), appearance);

        let events = world.step(Action::Use(0));

        assert_eq!(world.player.hp, 25);
        assert_eq!(world.turn, 1);
        assert!(world.player.inventory.is_empty());
        assert_eq!(
            world.display_name("potion_healing"),
            item_template("potion_healing").name
        );

        let used = events
            .iter()
            .position(|event| matches!(event, Event::ItemUsed { .. }))
            .expect("ItemUsed event");
        let identified = events
            .iter()
            .position(|event| matches!(event, Event::ItemIdentified { .. }))
            .expect("ItemIdentified event");

        assert!(used < identified, "events were {events:?}");
        assert!(events.iter().any(|event| matches!(
            event,
            Event::ItemUsed { display_name, effect }
                if *display_name == appearance && *effect == content::Effect::Heal(15)
        )));
        assert!(events.iter().any(|event| matches!(
            event,
            Event::ItemIdentified { id, real_name }
                if *id == "potion_healing" && real_name == "Mikstura leczenia"
        )));
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Healed { amount } if *amount == 15))
        );
    }

    #[test]
    fn using_a_potion_at_full_health_has_no_effect() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.hp = world.player.max_hp_total();
        world.player.inventory.push(InvItem {
            template_id: "potion_healing",
        });
        let turn = world.turn;

        let events = world.step(Action::Use(0));

        assert_eq!(events, vec![Event::NoEffect]);
        assert_eq!(world.turn, turn);
        assert_eq!(world.player.inventory.len(), 1);
        assert!(!world.identified.contains("potion_healing"));
    }

    #[test]
    fn mapping_scroll_reveals_the_layout_without_changing_visibility() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.map.compute_fov(world.player.pos, FOV_RADIUS);
        world.player.inventory.push(InvItem {
            template_id: "scroll_mapping",
        });

        let visible_before: Vec<bool> = (0..i32::from(world.map.height()))
            .flat_map(|y| (0..i32::from(world.map.width())).map(move |x| Point::new(x, y)))
            .map(|point| world.map.is_visible(point))
            .collect();

        let events = world.step(Action::Use(0));

        assert!(world.player.inventory.is_empty());
        assert_eq!(world.turn, 1);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::ItemUsed { effect, .. } if *effect == content::Effect::MagicMapping))
        );

        let mut index = 0;

        for y in 0..i32::from(world.map.height()) {
            for x in 0..i32::from(world.map.width()) {
                let point = Point::new(x, y);

                assert!(world.map.is_explored(point), "{point} stayed unexplored");
                assert_eq!(
                    world.map.is_visible(point),
                    visible_before[index],
                    "visibility changed at {point}"
                );
                index += 1;
            }
        }
    }

    #[test]
    fn blink_scroll_teleports_to_a_walkable_tile() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.inventory.push(InvItem {
            template_id: "scroll_blink",
        });

        world.step(Action::Use(0));

        assert!(world.map.is_walkable(world.player.pos));
        assert_eq!(world.turn, 1);
        assert!(world.player.inventory.is_empty());
    }

    #[test]
    fn blink_never_lands_on_a_monster() {
        // Every free tile of a tiny room is occupied: blink must stay put.
        let mut world = room_world(Point::new(2, 2), Tile::Floor);

        for y in 1..4 {
            for x in 1..4 {
                let point = Point::new(x, y);

                if point != world.player.pos {
                    world.monsters.push(Monster::new(template("rat"), point));
                }
            }
        }

        let before = world.player.pos;
        world.blink();
        assert_eq!(world.player.pos, before);

        // On an open map repeated blinks never share a tile with a monster.
        let mut world = world_from_map(open_map(20), Point::new(2, 2));

        for point in [Point::new(5, 5), Point::new(6, 6), Point::new(7, 7)] {
            world.monsters.push(Monster::new(template("rat"), point));
        }

        for _ in 0..200 {
            world.blink();

            assert!(
                world
                    .monsters
                    .iter()
                    .all(|monster| monster.pos != world.player.pos),
                "blink landed on a monster at {}",
                world.player.pos
            );
        }
    }

    #[test]
    fn display_name_hides_unidentified_consumables() {
        let world = world_from_map(open_map(12), Point::new(2, 2));

        assert_eq!(
            world.display_name("potion_healing"),
            world.disguises["potion_healing"]
        );
        assert_eq!(world.display_name("rusty_sword"), "Rdzawy miecz");
        assert_eq!(
            world.display_name("scroll_mapping"),
            world.disguises["scroll_mapping"]
        );
    }

    #[test]
    fn new_known_starts_with_profile_identifications() {
        let known: BTreeSet<String> = ["potion_healing".to_owned(), "not_an_item".to_owned()]
            .into_iter()
            .collect();

        let world = World::new_known(5, &known);

        assert_eq!(
            world.display_name("potion_healing"),
            item_template("potion_healing").name
        );
        assert_eq!(world.identified.len(), 1);
        assert!(!world.disguises.is_empty());
    }

    #[test]
    fn different_seeds_shuffle_the_disguises() {
        let mut different = 0;
        let total = 100;

        for seed in 0..total {
            if build_disguises(seed) != build_disguises(seed + 1000) {
                different += 1;
            }
        }

        assert!(
            different * 100 >= total * 90,
            "only {different} of {total} seed pairs differed"
        );
    }

    #[test]
    fn dropping_an_item_returns_it_to_the_floor_without_a_turn() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world
            .monsters
            .push(Monster::new(template("cultist"), Point::new(3, 2)));
        world.player.inventory.push(InvItem {
            template_id: "potion_healing",
        });
        let turn = world.turn;
        let hp = world.player.hp;

        let events = world.step(Action::Drop(0));

        assert_eq!(world.turn, turn);
        assert_eq!(world.player.hp, hp);
        assert!(world.player.inventory.is_empty());
        assert_eq!(world.ground.len(), 1);
        assert_eq!(world.ground[0].pos, world.player.pos);
        assert_eq!(world.ground[0].template_id, "potion_healing");
        assert!(matches!(events.as_slice(), [Event::ItemDropped { .. }]));
    }

    #[test]
    fn out_of_range_item_actions_do_not_panic() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let turn = world.turn;

        assert!(world.step(Action::Use(999)).is_empty());
        assert!(world.step(Action::Equip(999)).is_empty());
        assert!(world.step(Action::Drop(999)).is_empty());

        assert_eq!(world.turn, turn);
        assert!(world.player.inventory.is_empty());
    }

    fn player_hit_damage(weapon: Option<&'static str>) -> i32 {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.equipment.set(Slot::Weapon, weapon);

        let mut skeleton = Monster::new(template("skeleton"), Point::new(3, 2));
        skeleton.hp = 100;
        world.monsters.push(skeleton);

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        events
            .iter()
            .find_map(|event| match event {
                Event::PlayerHit { damage, .. } => Some(*damage),
                _ => None,
            })
            .expect("player hit event")
    }

    fn monster_hit_damage(armor: Option<&'static str>) -> i32 {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.equipment.set(Slot::Armor, armor);
        world
            .monsters
            .push(Monster::new(template("cultist"), Point::new(3, 2)));

        let events = world.step(Action::Wait);

        events
            .iter()
            .find_map(|event| match event {
                Event::MonsterHit { damage, .. } => Some(*damage),
                _ => None,
            })
            .expect("monster hit event")
    }

    #[test]
    fn attacks_use_equipment_totals() {
        let plain = player_hit_damage(None);
        let with_axe = player_hit_damage(Some("war_axe"));

        assert_eq!(with_axe, plain + 3, "axe did not raise player damage");

        let unarmored = monster_hit_damage(None);
        let armored = monster_hit_damage(Some("chain_mail"));

        assert!(
            armored < unarmored,
            "armor did not lower incoming damage: {unarmored} vs {armored}"
        );
    }

    fn skill_xp(world: &World, skill: SkillId) -> u32 {
        world.skills.xp[skill.index()]
    }

    #[test]
    fn a_hit_awards_combat_and_melee_xp() {
        let mut bare = world_from_map(open_map(12), Point::new(2, 2));
        let mut skeleton = Monster::new(template("skeleton"), Point::new(3, 2));
        skeleton.hp = 100;
        bare.monsters.push(skeleton);
        bare.step(Action::Move { dx: 1, dy: 0 });

        assert_eq!(skill_xp(&bare, SkillId::Combat), 2);
        assert_eq!(skill_xp(&bare, SkillId::Melee), 0);

        let mut armed = world_from_map(open_map(12), Point::new(2, 2));
        armed.player.equipment.set(Slot::Weapon, Some("war_axe"));
        let mut skeleton = Monster::new(template("skeleton"), Point::new(3, 2));
        skeleton.hp = 100;
        armed.monsters.push(skeleton);
        armed.step(Action::Move { dx: 1, dy: 0 });

        assert_eq!(skill_xp(&armed, SkillId::Combat), 2);
        assert_eq!(skill_xp(&armed, SkillId::Melee), 2);
    }

    #[test]
    fn a_kill_awards_extra_combat_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let mut rat = Monster::new(template("rat"), Point::new(3, 2));
        rat.hp = 1;
        world.monsters.push(rat);

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        // Two XP for the hit, five for the kill.
        assert_eq!(skill_xp(&world, SkillId::Combat), 7);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::MonsterKilled { .. }))
        );
    }

    #[test]
    fn using_a_consumable_awards_magic_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.hp = 10;
        world.player.inventory.push(InvItem {
            template_id: "potion_healing",
        });

        world.step(Action::Use(0));

        assert_eq!(skill_xp(&world, SkillId::Magic), 3);
    }

    #[test]
    fn moving_near_a_monster_awards_stealth_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world
            .monsters
            .push(Monster::new(template("skeleton"), Point::new(7, 2)));

        world.step(Action::Move { dx: 1, dy: 0 });

        assert_eq!(skill_xp(&world, SkillId::Stealth), 1);
    }

    #[test]
    fn stealth_needs_line_of_sight_not_just_distance() {
        // Same geometry for both worlds; only the separating wall differs.
        let mut blocked = world_from_map(open_map(12), Point::new(2, 2));
        for y in 1..11 {
            blocked.map.set(Point::new(5, y), Tile::Wall);
        }
        blocked
            .monsters
            .push(Monster::new(template("skeleton"), Point::new(7, 2)));

        blocked.step(Action::Move { dx: 1, dy: 0 });

        assert!(
            !blocked.map.is_visible(Point::new(7, 2)),
            "the wall must hide the monster"
        );
        assert_eq!(
            skill_xp(&blocked, SkillId::Stealth),
            0,
            "moving near a hidden monster must not train Stealth"
        );

        let mut open = world_from_map(open_map(12), Point::new(2, 2));
        open.monsters
            .push(Monster::new(template("skeleton"), Point::new(7, 2)));

        open.step(Action::Move { dx: 1, dy: 0 });

        assert!(open.map.is_visible(Point::new(7, 2)));
        assert_eq!(skill_xp(&open, SkillId::Stealth), 1);
    }

    #[test]
    fn a_skill_level_up_emits_skill_raised_from_step() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let mut skeleton = Monster::new(template("skeleton"), Point::new(3, 2));
        skeleton.hp = 100;
        world.monsters.push(skeleton);
        // One point below the level-two threshold; a hit adds +2 Combat.
        world.skills.xp[SkillId::Combat.index()] = crate::sim::skills::XP_PER_LEVEL - 1;

        let events = world.step(Action::Move { dx: 1, dy: 0 });

        assert_eq!(world.skills.level(SkillId::Combat), 2);
        assert!(
            events.iter().any(|event| matches!(
                event,
                Event::SkillRaised {
                    skill: SkillId::Combat,
                    level: 2
                }
            )),
            "events were: {events:?}"
        );
    }

    #[test]
    fn a_rat_can_poison_on_hit() {
        let mut world = world_from_map(open_map(20), Point::new(2, 2));
        world.player.hp = 100_000;
        world.player.max_hp = 100_000;
        world
            .monsters
            .push(Monster::new(template("rat"), Point::new(3, 2)));

        let mut applied = false;

        for _ in 0..128 {
            let events = world.step(Action::Wait);

            if events.iter().any(|event| {
                matches!(
                    event,
                    Event::StatusApplied {
                        kind: StatusKind::Poison,
                        ..
                    }
                )
            }) {
                applied = true;
                break;
            }
        }

        assert!(applied, "a rat never inflicted poison in 128 turns");
    }

    #[test]
    fn waiting_awards_no_skill_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));

        world.step(Action::Wait);

        for skill in SkillId::ALL {
            assert_eq!(skill_xp(&world, skill), 0, "wait trained {skill:?}");
        }
    }

    #[test]
    fn receiving_a_hit_awards_dodge_xp() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world
            .monsters
            .push(Monster::new(template("skeleton"), Point::new(3, 2)));

        world.step(Action::Wait);

        assert_eq!(skill_xp(&world, SkillId::Dodge), 1);
    }

    #[test]
    fn a_strength_potion_grants_a_temporary_attack_bonus() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let base = world.player.attack_total();
        world.player.inventory.push(InvItem {
            template_id: "potion_strength",
        });

        let events = world.step(Action::Use(0));

        assert_eq!(
            world.player.statuses,
            vec![Status::new(StatusKind::Strength, 10)]
        );
        assert_eq!(world.player.attack_total(), base + 2);
        assert!(events.iter().any(|event| matches!(
            event,
            Event::StatusApplied {
                kind: StatusKind::Strength,
                turns: 10
            }
        )));
    }

    #[test]
    fn strength_expires_after_its_turns() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.statuses = vec![Status::new(StatusKind::Strength, 1)];
        let base = world.player.attack_total();

        let events = world.step(Action::Wait);

        assert!(world.player.statuses.is_empty());
        assert_eq!(world.player.attack_total(), base - 2);
        assert!(events.iter().any(|event| matches!(
            event,
            Event::StatusExpired {
                kind: StatusKind::Strength
            }
        )));
    }

    #[test]
    fn bleed_ticks_each_turn_and_then_expires() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.statuses = vec![Status::new(StatusKind::Bleed, 2)];
        let hp = world.player.hp;

        let first = world.step(Action::Wait);

        assert_eq!(world.player.hp, hp - status::STATUS_DAMAGE);
        assert_eq!(world.player.statuses[0].remaining, 1);
        assert!(first.iter().any(|event| matches!(
            event,
            Event::StatusTicked {
                kind: StatusKind::Bleed,
                damage: status::STATUS_DAMAGE
            }
        )));

        let second = world.step(Action::Wait);

        assert_eq!(world.player.hp, hp - 2 * status::STATUS_DAMAGE);
        assert!(world.player.statuses.is_empty());
        assert!(second.iter().any(|event| matches!(
            event,
            Event::StatusExpired {
                kind: StatusKind::Bleed
            }
        )));
    }

    #[test]
    fn a_status_applied_this_turn_does_not_tick_yet() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.inventory.push(InvItem {
            template_id: "potion_strength",
        });

        world.step(Action::Use(0));

        assert_eq!(world.player.statuses[0].remaining, 10);
    }

    #[test]
    fn a_status_can_end_the_run_without_monster_ai() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.hp = 1;
        world.player.statuses = vec![Status::new(StatusKind::Bleed, 5)];
        // A monster that would attack if the AI ran.
        world
            .monsters
            .push(Monster::new(template("cultist"), Point::new(3, 2)));

        let events = world.step(Action::Wait);

        assert_eq!(world.player.hp, 0);
        assert_eq!(
            world.state,
            GameState::Dead {
                cause: Cause::Status(StatusKind::Bleed)
            }
        );
        assert!(events.iter().any(|event| matches!(
            event,
            Event::PlayerDiedByStatus {
                kind: StatusKind::Bleed
            }
        )));
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, Event::MonsterHit { .. })),
            "monster AI must not run after a status death: {events:?}"
        );
    }

    #[test]
    fn a_ghoul_can_inflict_bleed_on_hit() {
        let mut world = world_from_map(open_map(20), Point::new(2, 2));
        world.player.hp = 100_000;
        world.player.max_hp = 100_000;
        world
            .monsters
            .push(Monster::new(template("ghoul"), Point::new(3, 2)));

        let mut applied = false;

        for _ in 0..64 {
            let events = world.step(Action::Wait);

            if events.iter().any(|event| {
                matches!(
                    event,
                    Event::StatusApplied {
                        kind: StatusKind::Bleed,
                        ..
                    }
                )
            }) {
                applied = true;
                break;
            }
        }

        assert!(applied, "a ghoul never inflicted bleed in 64 turns");
    }

    #[test]
    fn unequipping_returns_the_item_to_the_inventory_for_free() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.equipment.set(Slot::Weapon, Some("war_axe"));
        let turn = world.turn;

        let events = world.step(Action::Unequip(Slot::Weapon));

        assert_eq!(world.turn, turn, "unequipping must be free");
        assert_eq!(world.player.equipment.get(Slot::Weapon), None);
        assert_eq!(world.player.inventory.len(), 1);
        assert_eq!(world.player.inventory[0].template_id, "war_axe");
        assert!(matches!(
            events.as_slice(),
            [Event::ItemUnequipped {
                slot: Slot::Weapon,
                ..
            }]
        ));
    }

    #[test]
    fn unequipping_an_empty_slot_costs_nothing() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        let turn = world.turn;

        let events = world.step(Action::Unequip(Slot::Armor));

        assert_eq!(events, vec![Event::NoEffect]);
        assert_eq!(world.turn, turn);
    }

    #[test]
    fn unequipping_into_a_full_inventory_reports_it() {
        let mut world = world_from_map(open_map(12), Point::new(2, 2));
        world.player.equipment.set(Slot::Weapon, Some("war_axe"));

        for _ in 0..INVENTORY_MAX {
            world.player.inventory.push(InvItem {
                template_id: "rusty_sword",
            });
        }

        let turn = world.turn;
        let events = world.step(Action::Unequip(Slot::Weapon));

        assert_eq!(events, vec![Event::InventoryFull]);
        assert_eq!(world.turn, turn);
        assert_eq!(world.player.equipment.get(Slot::Weapon), Some("war_axe"));
    }
}
