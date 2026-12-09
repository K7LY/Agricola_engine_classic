#[cfg(test)]
mod auction_recovery_tests;

use agricola_core::cards::{CardId, Deck};
use agricola_core::{
    Command, CommandSource, Game, GameRecord, Good, Observation, PLAYER_COUNT, Phase, RuleError,
    RulesRevision, Transition,
};
use clap::{ArgGroup, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SAVE_FORMAT: &str = "agricola-cli-v239";
const ENGINE_REVISION: &str = agricola_core::CURRENT_RULES_REVISION;
const MAX_SAVE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 1024 * 1024;

#[derive(Debug)]
struct CommittedButNotSynced(io::Error);

impl std::fmt::Display for CommittedButNotSynced {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "save was replaced but directory synchronization failed; read state or retry the same command ID: {}",
            self.0
        )
    }
}

impl Error for CommittedButNotSynced {}

#[derive(Parser)]
#[command(
    name = "agricola",
    version,
    about = "Classic Farm Engine for five players"
)]
struct Cli {
    /// Private local save file. Player IDs and worker IDs are zero-based.
    #[arg(long, global = true, default_value = ".local-games/game.json")]
    save: PathBuf,
    /// Player whose observation is returned (0..4).
    #[arg(long, global = true, default_value_t = 0)]
    viewer: usize,
    /// Bot/learning session: all commands are forward-only.
    #[arg(long, global = true)]
    bot: bool,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Submit a secret food bid for the current scheduled auction.
    BidAuction {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        auction: String,
        #[arg(long)]
        food: u32,
        #[arg(long)]
        id: String,
    },
    /// Deposit on the owned card's immediate instruction, or withdraw its food.
    StoredGood {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        source: String,
        #[arg(long)]
        action: String,
        #[arg(long)]
        amount: u32,
        #[arg(long)]
        id: String,
    },
    /// Return personal resources using an active Pilgrim source.
    ReturnPersonalGood {
        #[arg(long)]
        player: usize,
        /// Source reference from the current observation, as a JSON object.
        #[arg(long)]
        source: String,
        #[arg(long, value_parser = ["wood", "clay", "reed", "stone", "grain", "vegetable"])]
        good: String,
        #[arg(long)]
        amount: u32,
        #[arg(long)]
        id: String,
    },
    /// List source-backed card definitions and pure rule metadata; no save needed.
    Catalog {
        /// Include identity metadata for every active AG1 card.
        #[arg(long)]
        all: bool,
    },
    /// Create a new game; never overwrite an existing save.
    New {
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, default_value_t = 0)]
        starting_player: usize,
        /// Decks used for the ordinary seven-occupation/seven-minor deal.
        #[arg(
            long,
            value_delimiter = ',',
            value_parser = [
                "alpha", "beta", "bi", "cz", "delta", "e", "epsilon", "fl", "fr",
                "g", "gamma", "i", "k", "nl", "o", "p", "wa", "z"
            ],
            default_value = "e,i,k"
        )]
        decks: Vec<String>,
    },
    /// Show the viewer-safe state, including any in-flight operation.
    Show,
    /// List executable commands at the current decision or continuation.
    Actions,
    /// Skip a work turn owed to Oyster Eater, retaining the family member for later.
    SkipOysterTurn {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Skip a real work turn through an active source card and receive one food or wood.
    SkipWorkTurn {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        source: String,
        #[arg(long, value_parser = ["food", "wood"])]
        good: String,
        #[arg(long)]
        id: String,
    },
    /// Place an eligible person on an owned card; advance resolves the turn.
    #[command(group(ArgGroup::new("person").required(true).args(["worker", "guest", "reed_hut"])))]
    PlacePersonOnCard {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        worker: Option<usize>,
        #[arg(long)]
        guest: Option<usize>,
        #[arg(long)]
        reed_hut: bool,
        #[arg(long)]
        card: CardId,
        #[arg(long)]
        id: String,
    },
    /// Start placement and action resolution; advance continues its stages.
    Place {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        worker: usize,
        #[arg(long)]
        space: String,
        #[arg(long)]
        id: String,
    },
    /// Keep the Coffee House visitor in ordinary turn order this round.
    DeclineCoffeePriority {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Choose the family piece, residence, and any permission to grow without a room.
    FamilyGrowthDestination {
        #[arg(long)]
        player: usize,
        #[arg(long, value_parser = ["supply", "reed-hut-resident", "backyard", "backyard-reed-hut", "field-shelter", "field-shelter-reed-hut", "country-doctor", "country-doctor-reed-hut"])]
        destination: String,
        /// Row-major upper-left cell of the Backyard area.
        #[arg(long, required_if_eq_any([("destination", "backyard"), ("destination", "backyard-reed-hut")]), value_parser = clap::value_parser!(u8).range(0..=14))]
        corner: Option<u8>,
        #[arg(long)]
        id: String,
    },
    /// Place the Reed Hut resident after eligible family and guests.
    PlaceReedHut {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        space: String,
        #[arg(long)]
        id: String,
    },
    /// Move an eligible family person after ordinary placements finish.
    MoveFamily {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        worker: usize,
        #[arg(long)]
        source: agricola_core::cards::CardId,
        #[arg(long)]
        space: String,
        #[arg(long)]
        id: String,
    },
    /// Move an eligible guest or Reed Hut resident after ordinary placements finish.
    #[command(group(ArgGroup::new("person").required(true).args(["guest", "reed_hut"])))]
    MovePerson {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        guest: Option<usize>,
        #[arg(long)]
        reed_hut: bool,
        #[arg(long)]
        source: CardId,
        #[arg(long)]
        space: String,
        #[arg(long)]
        id: String,
    },
    /// Decline the remaining end-work movement opportunities.
    FinishWorkMovements {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Place one eligible guest on an action space.
    PlaceGuest {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        guest: usize,
        #[arg(long)]
        space: String,
        #[arg(long)]
        id: String,
    },
    /// Accept or decline one delayed guest before the final placement action ends.
    ChooseDelayedGuest {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        guest: usize,
        #[arg(long, action = clap::ArgAction::Set, required = true)]
        use_guest: bool,
        #[arg(long)]
        id: String,
    },
    /// Choose a farm plan for the pending action; cells are row-major 0..14.
    Farm {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        plan: String,
        /// Ordered JSON room base choices; defaults to ordinary costs.
        #[arg(long)]
        room_costs: Option<String>,
        /// JSON HouseCostPlan for a paid renovation.
        #[arg(long)]
        renovation_cost: Option<String>,
        /// JSON clay/stone amounts replacing the stable or fence Wood cost.
        #[arg(long)]
        wood_substitution: Option<String>,
        /// JSON Wood Carver scope for this farm action.
        #[arg(long)]
        wood_carver: Option<String>,
        /// Keep Hedge Keeper available for a later fence operation in this work turn.
        #[arg(long)]
        decline_hedge_keeper: bool,
        /// Number of stable or fence Wood units to pay with Stone.
        #[arg(long)]
        stone_wood: Option<u32>,
        #[arg(long)]
        id: String,
    },
    /// Choose the sheep/food, boar, or paid cattle branch of the five-player space.
    ChooseAnimal {
        #[arg(long)]
        player: usize,
        #[arg(long, value_parser = ["sheep_and_food", "boar", "cattle"])]
        choice: String,
        #[arg(long)]
        id: String,
    },
    /// Take accumulated food from the five-player room-or-traveling-players space.
    ChooseTravelingPlayers {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Choose the reward on a card action space.
    ChooseCardActionSpace {
        #[arg(long)]
        player: usize,
        #[arg(long, value_parser = ["goods", "bonus_points", "return_begging"])]
        choice: String,
        #[arg(long, required_if_eq("choice", "return_begging"), value_parser = clap::value_parser!(u8).range(0..=2))]
        amount: Option<u8>,
        #[arg(long)]
        id: String,
    },
    /// Choose family growth on the five-player occupation-or-growth space.
    ChooseFamilyGrowth {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Set animal placements and explicitly release any animals not kept.
    Housing {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        plan: String,
        #[arg(long)]
        id: String,
    },
    /// Choose early-harvest offspring before their cooking and housing decision.
    EarlyBreed {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        offspring: String,
        #[arg(long)]
        id: String,
    },
    /// Choose compatible offspring and their complete final animal layout.
    Breed {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        offspring: String,
        #[arg(long)]
        placements: String,
        #[arg(long)]
        id: String,
    },
    /// Let Perpetual Student select a random occupation from the whole hand.
    ChooseRandomOccupation {
        #[arg(long)]
        id: String,
        #[arg(long)]
        player: usize,
        #[arg(long, default_value = "{\"kind\":\"resources\"}")]
        cost: String,
    },
    /// Use Schoolhouse to play an occupation for one food at an improvement opportunity.
    UseSchoolhouse {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Replace one original action-space improvement opportunity before purchase.
    ChooseImprovementReplacement {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        opportunity_index: usize,
        #[arg(long)]
        id: String,
    },
    /// Choose a supported occupation or improvement at its pending action.
    ChooseCard {
        #[arg(long)]
        player: usize,
        /// Source card ID, for example 101001 for the two-clay fireplace.
        #[arg(long)]
        card: String,
        #[arg(long, default_value = "{\"kind\":\"resources\"}")]
        cost: String,
        #[arg(long)]
        id: String,
    },
    /// Place the fence marker on an action space returned by actions.
    ChooseFenceMarker {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        source_card: String,
        #[arg(long)]
        space: String,
        #[arg(long)]
        id: String,
    },
    /// Privately inspect unrevealed round cards through the specified owned card.
    InspectFutureRounds {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
        #[arg(long)]
        source_card: CardId,
    },
    /// Submit the frozen private quote and permitted positions as JSON.
    ReorderFutureRounds {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        order: String,
        #[arg(long)]
        id: String,
    },
    /// Choose which exposed stage-five round card opens in round twelve.
    ChooseFutureRoundOrder {
        #[arg(long)]
        player: usize,
        #[arg(long, value_parser = ["plow_then_growth", "growth_then_plow"])]
        order: String,
        #[arg(long)]
        id: String,
    },
    /// Keep drawn occupations or select a kept occupation through Governor.
    ChooseGovernor {
        #[arg(long)]
        player: usize,
        /// Position choice from the owner observation, as JSON.
        #[arg(long)]
        choice: String,
        #[arg(long)]
        id: String,
    },
    /// Choose one printed result of the card currently being played.
    ChooseImmediateCardEffect {
        #[arg(long)]
        player: usize,
        /// Source card ID returned by actions.
        #[arg(long)]
        source_card: String,
        /// Typed immediate option returned by actions, supplied as JSON.
        #[arg(long)]
        option: String,
        #[arg(long)]
        id: String,
    },
    ChooseImmediateRemodel {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        source_card: String,
        /// Stable and room cells returned by actions, as JSON.
        #[arg(long)]
        choice: String,
        #[arg(long)]
        id: String,
    },
    ChooseImmediateAnimalPurchase {
        #[arg(long)]
        player: usize,
        /// Source card ID returned by actions.
        #[arg(long)]
        source_card: String,
        /// Chosen animal purchase returned by actions, supplied as a JSON object.
        #[arg(long)]
        purchase: String,
        #[arg(long)]
        id: String,
    },
    ChooseCropWithdrawal {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        source_card: String,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        amount: u32,
        #[arg(long)]
        id: String,
    },
    /// Resolve one available ability or due reservation at the current timing.
    ChooseEffect {
        #[arg(long)]
        player: usize,
        /// Typed key returned by actions, supplied as a JSON object.
        #[arg(long)]
        key: String,
        #[arg(long)]
        id: String,
    },
    /// Resolve one choice-valued ability with one option returned by actions.
    ChooseEffectOption {
        #[arg(long)]
        player: usize,
        /// Typed key returned by actions, supplied as a JSON object.
        #[arg(long)]
        key: String,
        /// Typed option returned by actions, supplied as a JSON object.
        #[arg(long)]
        option: String,
        #[arg(long)]
        id: String,
    },
    /// Accept or decline the current source-qualified table offer.
    ChooseTableConversion {
        #[arg(long)]
        player: usize,
        /// Offer reference returned by actions, supplied as a JSON object.
        #[arg(long)]
        offer: String,
        #[arg(long, action = clap::ArgAction::Set, required = true)]
        accept: bool,
        #[arg(long)]
        id: String,
    },
    /// End this player's timing choices when no mandatory effect remains.
    FinishTiming {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Use an owned card's conversion recipe at an available decision.
    ConvertCard {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        card: String,
        #[arg(long)]
        recipe_index: usize,
        #[arg(long)]
        units: u32,
        #[arg(long)]
        id: String,
    },
    /// Open a baking opportunity with its first positive grain conversion.
    BeginBake {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        card: String,
        #[arg(long)]
        recipe_index: usize,
        #[arg(long)]
        units: u32,
        #[arg(long)]
        id: String,
    },
    /// Convert several recipes simultaneously; selections is a JSON array.
    ConvertCardBatch {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        selections: String,
        #[arg(long)]
        id: String,
    },
    /// Convert several recipes simultaneously; selections is a JSON array.
    BeginBakeBatch {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        selections: String,
        #[arg(long)]
        id: String,
    },
    /// Finish baking, or decline an oven's optional offer before starting it.
    FinishBake {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    ConvertForcedGrain {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        amount: u32,
        #[arg(long)]
        id: String,
    },
    /// Finish a composite action once its required work is complete.
    #[command(name = "finish-action")]
    Finish {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Keep a freshly harvested card vegetable or convert it immediately.
    ChooseHarvest {
        #[arg(long)]
        player: usize,
        /// Exact receipt reference from the harvest observation, as JSON.
        #[arg(long)]
        receipt: String,
        #[arg(long, value_parser = ["keep-vegetable", "convert-to-food4"])]
        choice: String,
        #[arg(long)]
        id: String,
    },
    /// Feed one current two-food person with one clay paid onto Hunger Wall.
    FeedWithClay {
        #[arg(long)]
        player: usize,
        /// Exact card source from the feeding observation, supplied as JSON.
        #[arg(long)]
        source: String,
        /// Exact person from the feeding observation, supplied as JSON.
        #[arg(long)]
        worker: String,
        #[arg(long)]
        food: u32,
        #[arg(long)]
        id: String,
    },
    /// Supply food at harvest; each unpaid required food becomes a begging card.
    Feed {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        food: u32,
        #[arg(long)]
        id: String,
    },
    /// Convert personal grain or vegetables into one food per good.
    ConvertRaw {
        #[arg(long)]
        player: usize,
        #[arg(long, value_parser = ["grain", "vegetable"])]
        good: String,
        #[arg(long)]
        amount: u32,
        #[arg(long)]
        id: String,
    },
    /// Advance one automatic resolution stage and persist its position.
    Advance {
        #[arg(long)]
        id: String,
    },
    /// Undo the latest eligible player's attempt, including in-flight goods.
    Undo {
        #[arg(long)]
        player: usize,
        #[arg(long)]
        id: String,
    },
    /// Submit the same structured command used by GUI and learning adapters.
    Command {
        #[arg(long)]
        id: String,
        #[arg(long)]
        json: String,
    },
    /// Show a deterministic baseline recommendation without changing state.
    Recommend,
    /// Apply up to N baseline commands, including automatic continuation stages.
    Auto {
        #[arg(long, default_value_t = 4096, value_parser = clap::value_parser!(u16).range(1..=4096))]
        steps: u16,
        /// Stop at the end of this work phase, before returning home.
        #[arg(long)]
        stop_at_work_end: bool,
    },
    /// Export final surviving decisions; automatic progress and undo are omitted.
    Record,
    /// Replay surviving decisions through automatic stages and return a read-only view.
    Replay {
        /// Read a public GameRecord JSON file instead of deriving one from --save.
        #[arg(long, value_name = "PATH")]
        record: Option<PathBuf>,
    },
    /// Serve JSON Lines requests over stdin/stdout. Diagnostics never enter stdout.
    Serve,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecoveryCommand {
    id: String,
    command: Command,
    source: CommandSource,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    format: String,
    engine_revision: String,
    seed: u64,
    starting_player: usize,
    decks: Vec<Deck>,
    recovery_commands: Vec<RecoveryCommand>,
}

impl Save {
    fn reconstruct(&self) -> Result<Game> {
        if self.format != SAVE_FORMAT {
            return Err("unsupported save format or engine revision".into());
        }
        let revision = RulesRevision::parse(Some(&self.engine_revision))?;
        if revision != RulesRevision::CURRENT {
            for record in &self.recovery_commands {
                revision.check_recovery_command(&record.command)?;
            }
        }
        let mut game = Game::with_decks(self.seed, self.starting_player, self.decks.clone())?;
        for record in &self.recovery_commands {
            match record.source {
                CommandSource::Human => game.apply(&record.id, record.command.clone())?,
                CommandSource::Bot => game.apply_bot(&record.id, record.command.clone())?,
            };
            revision.check_reconstructed_state(&mut game)?;
        }
        game.validate()?;
        Ok(game)
    }
}

/// The stable lock inode is separate from the save inode replaced by rename.
/// Kernel locks are released on exit, including an interrupted writer.
struct Store {
    path: PathBuf,
    _lock: File,
    #[cfg(test)]
    fail_directory_sync: bool,
}

impl Store {
    fn open(path: &Path, create_parent: bool) -> Result<Self> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if create_parent {
            fs::create_dir_all(parent)?;
        }
        let parent = parent.canonicalize()?;
        let name = path.file_name().ok_or("save path must name a file")?;
        let path = parent.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("save path must not be a symbolic link".into());
        }
        let lock_path = path.with_file_name(format!("{}.lock", name.to_string_lossy()));
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(lock_path)?;
        lock.try_lock()
            .map_err(|error| format!("save is busy or cannot be locked: {error}"))?;
        Ok(Self {
            path,
            _lock: lock,
            #[cfg(test)]
            fail_directory_sync: false,
        })
    }

    fn load(&self) -> Result<Save> {
        let bytes = read_limited(&self.path, "save")?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn write(&self, save: &Save, create: bool) -> Result<()> {
        if create && self.path.exists() {
            return Err("save already exists; select another --save path".into());
        }
        let mut bytes = serde_json::to_vec_pretty(save)?;
        bytes.push(b'\n');
        if bytes.len() as u64 > MAX_SAVE_BYTES {
            return Err("save exceeds size limit".into());
        }
        let temp_path = self.path.with_file_name(format!(
            ".{}.{}.tmp",
            self.path
                .file_name()
                .ok_or("invalid save path")?
                .to_string_lossy(),
            std::process::id()
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut temp = options.open(&temp_path)?;
        let result = (|| -> Result<()> {
            temp.write_all(&bytes)?;
            temp.sync_all()?;
            fs::rename(&temp_path, &self.path)?;
            self.sync_directory().map_err(CommittedButNotSynced)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }
        result
    }

    fn sync_directory(&self) -> io::Result<()> {
        #[cfg(test)]
        if self.fail_directory_sync {
            return Err(io::Error::other("injected directory sync failure"));
        }
        #[cfg(unix)]
        File::open(self.path.parent().expect("canonical save has a parent"))?.sync_all()?;
        Ok(())
    }
}

fn read_limited(path: &Path, label: &str) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_SAVE_BYTES {
        return Err(format!("{label} exceeds size limit").into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_SAVE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SAVE_BYTES {
        return Err(format!("{label} exceeds size limit").into());
    }
    Ok(bytes)
}

struct Session {
    save: Save,
    game: Game,
    source: CommandSource,
}

impl Session {
    fn load(store: &Store, source: CommandSource) -> Result<Self> {
        let save = store.load()?;
        let game = save.reconstruct()?;
        Ok(Self { save, game, source })
    }

    fn construction_payment(
        &self,
        id: &str,
        player: usize,
        covered: u32,
    ) -> Result<agricola_core::ConstructionPayment> {
        if let Some(record) = self
            .save
            .recovery_commands
            .iter()
            .find(|record| record.id == id)
        {
            if record.source == self.source
                && let Command::ChooseFarm {
                    player: previous_player,
                    construction_payment: Some(payment),
                    ..
                } = &record.command
                && *previous_player == player
                && payment.covered_wood.get() == covered
            {
                return Ok(*payment);
            }
            return Err(RuleError::CommandIdConflict(id.to_owned()).into());
        }
        Ok(self.game.construction_payment(player, covered)?)
    }

    fn observe(&self, viewer: usize) -> Result<Observation> {
        Ok(match self.source {
            CommandSource::Human => self.game.observe(viewer)?,
            CommandSource::Bot => self.game.observe_bot(viewer)?,
        })
    }

    fn apply(&mut self, store: &Store, id: &str, command: Command, viewer: usize) -> Result<Value> {
        let transition = self.apply_command(store, id, command, viewer)?;
        Ok(json!({"transition": transition, "observation": self.observe(viewer)?}))
    }

    fn apply_command(
        &mut self,
        store: &Store,
        id: &str,
        command: Command,
        viewer: usize,
    ) -> Result<Transition> {
        if viewer >= PLAYER_COUNT {
            return Err(RuleError::InvalidPlayer(viewer).into());
        }
        // Stage both state and durable history; publish only after the save succeeds.
        let mut next = self.game.clone();
        let transition = match self.source {
            CommandSource::Human => next.apply(id, command.clone())?,
            CommandSource::Bot => next.apply_bot(id, command.clone())?,
        };
        if !self
            .save
            .recovery_commands
            .iter()
            .any(|record| record.id == id)
        {
            let mut save = self.save.clone();
            save.engine_revision = ENGINE_REVISION.into();
            save.recovery_commands.push(RecoveryCommand {
                id: id.to_string(),
                command,
                source: self.source,
            });
            if let Err(error) = store.write(&save, false) {
                // A successful rename is already visible to other readers. Keep
                // memory aligned even when its crash durability is uncertain.
                if error.is::<CommittedButNotSynced>() {
                    self.save = save;
                    self.game = next;
                }
                return Err(error);
            }
            self.save = save;
        }
        self.game = next;
        Ok(transition.for_viewer(viewer)?)
    }

    fn automatic_id(&self) -> String {
        let mut n = self.save.recovery_commands.len();
        loop {
            let candidate = format!("auto:{n}");
            if !self
                .save
                .recovery_commands
                .iter()
                .any(|record| record.id == candidate)
            {
                return candidate;
            }
            n += 1;
        }
    }
}

#[derive(Deserialize)]
struct Request {
    id: String,
    #[serde(flatten)]
    operation: RequestOperation,
}

#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
enum RequestOperation {
    Observe {
        player: usize,
    },
    Actions {
        player: usize,
    },
    Recommend {
        player: usize,
    },
    Apply {
        command: Box<Command>,
        #[serde(default)]
        viewer: usize,
    },
}

fn serve(store: &Store, session: &mut Session) -> Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut bytes = Vec::new();
        let count = input
            .by_ref()
            .take((MAX_REQUEST_BYTES + 1) as u64)
            .read_until(b'\n', &mut bytes)?;
        if count == 0 {
            break;
        }
        if bytes.len() > MAX_REQUEST_BYTES {
            writeln!(
                output,
                "{}",
                json!({"id": null, "ok": false, "error": "request exceeds size limit; stream closed"})
            )?;
            output.flush()?;
            break;
        }
        let raw = serde_json::from_slice::<Value>(&bytes);
        let id = raw
            .as_ref()
            .ok()
            .and_then(|value| value.get("id"))
            .cloned()
            .unwrap_or(Value::Null);
        let response = (|| -> Result<Value> {
            let request: Request = serde_json::from_value(raw?)?;
            if request.id.is_empty() {
                return Err("request id must not be empty".into());
            }
            match request.operation {
                RequestOperation::Observe { player } => {
                    Ok(serde_json::to_value(session.observe(player)?)?)
                }
                RequestOperation::Actions { player } => Ok(serde_json::to_value(
                    session.game.legal_actions_for(player)?,
                )?),
                RequestOperation::Recommend { player } => {
                    Ok(serde_json::to_value(session.game.recommend_for(player)?)?)
                }
                RequestOperation::Apply { command, viewer } => {
                    session.apply(store, &request.id, *command, viewer)
                }
            }
        })();
        let envelope = match response {
            Ok(result) => json!({"id": id, "ok": true, "result": result}),
            Err(error) => json!({"id": id, "ok": false, "error": error.to_string()}),
        };
        writeln!(output, "{envelope}")?;
        output.flush()?;
    }
    Ok(())
}

fn run(cli: Cli) -> Result<Option<Value>> {
    if let Action::Catalog { all } = &cli.action {
        return Ok(Some(if *all {
            serde_json::to_value(agricola_core::cards::all_metadata())?
        } else {
            serde_json::to_value(agricola_core::cards::catalog())?
        }));
    }
    if let Action::Replay { record: Some(path) } = &cli.action {
        let record: GameRecord = serde_json::from_slice(&read_limited(path, "record")?)?;
        let replayed = record.replay()?;
        return Ok(Some(
            json!({"record": replayed.record(), "observation": replayed.observe(cli.viewer)?}),
        ));
    }
    let store = Store::open(&cli.save, matches!(cli.action, Action::New { .. }))?;
    if let Action::New {
        seed,
        starting_player,
        decks,
    } = cli.action
    {
        let decks = decks
            .into_iter()
            .map(|deck| serde_json::from_value(Value::String(deck)))
            .collect::<serde_json::Result<Vec<Deck>>>()?;
        let game = Game::with_decks(seed, starting_player, decks)?;
        let observation = game.observe(cli.viewer)?;
        let save = Save {
            format: SAVE_FORMAT.to_string(),
            engine_revision: ENGINE_REVISION.to_string(),
            seed,
            starting_player,
            decks: observation.decks.clone(),
            recovery_commands: Vec::new(),
        };
        store.write(&save, true)?;
        return Ok(Some(serde_json::to_value(observation)?));
    }
    let source = if cli.bot || matches!(cli.action, Action::Auto { .. }) {
        CommandSource::Bot
    } else {
        CommandSource::Human
    };
    let mut session = Session::load(&store, source)?;
    let result = match cli.action {
        Action::New { .. } | Action::Catalog { .. } => unreachable!(),
        Action::Show => serde_json::to_value(session.observe(cli.viewer)?)?,
        Action::Record => serde_json::to_value(session.game.record())?,
        Action::Replay { record: None } => {
            let record = session.game.record();
            let replayed = record.replay()?;
            json!({"record": replayed.record(), "observation": replayed.observe(cli.viewer)?})
        }
        Action::Replay { record: Some(_) } => unreachable!("handled before opening a save"),
        Action::Actions => serde_json::to_value(session.game.legal_actions_for(cli.viewer)?)?,
        Action::Recommend => serde_json::to_value(session.game.recommend_for(cli.viewer)?)?,
        Action::SkipOysterTurn { player, id } => {
            session.apply(&store, &id, Command::SkipOysterTurn { player }, cli.viewer)?
        }
        Action::SkipWorkTurn {
            player,
            source,
            good,
            id,
        } => session.apply(
            &store,
            &id,
            Command::SkipWorkTurn {
                player,
                source: serde_json::from_str(&source)?,
                good: if good == "food" {
                    Good::Food
                } else {
                    Good::Wood
                },
            },
            cli.viewer,
        )?,
        Action::DeclineCoffeePriority { player, id } => session.apply(
            &store,
            &id,
            Command::DeclineCoffeePriority { player },
            cli.viewer,
        )?,
        Action::FamilyGrowthDestination {
            player,
            destination,
            corner,
            id,
        } => {
            use agricola_core::FamilyGrowthDestination;
            let destination = match destination.as_str() {
                "supply" => FamilyGrowthDestination::Supply,
                "reed-hut-resident" => FamilyGrowthDestination::ReedHutResident,
                "country-doctor" | "country-doctor-reed-hut" => {
                    FamilyGrowthDestination::CountryDoctor {
                        reed_hut: destination == "country-doctor-reed-hut",
                    }
                }
                "field-shelter" | "field-shelter-reed-hut" => {
                    FamilyGrowthDestination::FieldShelter {
                        backyard_corner: corner
                            .map(agricola_core::farm::CellId::try_from)
                            .transpose()?,
                        reed_hut: destination == "field-shelter-reed-hut",
                    }
                }
                _ => FamilyGrowthDestination::Backyard {
                    corner: agricola_core::farm::CellId::try_from(
                        corner.ok_or("a Backyard corner is required")?,
                    )?,
                    reed_hut: destination == "backyard-reed-hut",
                },
            };
            session.apply(
                &store,
                &id,
                Command::ChooseFamilyGrowthDestination {
                    player,
                    destination,
                },
                cli.viewer,
            )?
        }
        Action::PlaceReedHut { player, space, id } => session.apply(
            &store,
            &id,
            Command::PlaceReedHut { player, space },
            cli.viewer,
        )?,
        Action::MoveFamily {
            player,
            worker,
            source,
            space,
            id,
        } => session.apply(
            &store,
            &id,
            Command::MoveFamily {
                player,
                worker,
                source,
                space,
            },
            cli.viewer,
        )?,
        Action::MovePerson {
            player,
            guest,
            reed_hut,
            source,
            space,
            id,
        } => session.apply(
            &store,
            &id,
            Command::MovePerson {
                player,
                worker: match (guest, reed_hut) {
                    (Some(index), false) => agricola_core::WorkerRef::Guest { index },
                    (None, true) => agricola_core::WorkerRef::ReedHut,
                    _ => unreachable!("clap requires exactly one person selector"),
                },
                source,
                space,
            },
            cli.viewer,
        )?,
        Action::FinishWorkMovements { player, id } => session.apply(
            &store,
            &id,
            Command::FinishWorkMovements { player },
            cli.viewer,
        )?,
        Action::PlaceGuest {
            player,
            guest,
            space,
            id,
        } => session.apply(
            &store,
            &id,
            Command::PlaceGuest {
                player,
                guest,
                space,
            },
            cli.viewer,
        )?,
        Action::ChooseDelayedGuest {
            player,
            guest,
            use_guest,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseDelayedGuest {
                player,
                guest,
                use_guest,
            },
            cli.viewer,
        )?,
        Action::Place {
            player,
            worker,
            space,
            id,
        } => session.apply(
            &store,
            &id,
            Command::Place {
                player,
                worker,
                space,
            },
            cli.viewer,
        )?,
        Action::BidAuction {
            player,
            auction,
            food,
            id,
        } => session.apply(
            &store,
            &id,
            Command::BidAuction {
                player,
                auction: serde_json::from_str(&auction)?,
                food,
            },
            cli.viewer,
        )?,
        Action::ReturnPersonalGood {
            player,
            source,
            good,
            amount,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ReturnPersonalGood {
                player,
                source: serde_json::from_str(&source)?,
                good: serde_json::from_value(Value::String(good))?,
                amount,
            },
            cli.viewer,
        )?,
        Action::StoredGood {
            player,
            source,
            action,
            amount,
            id,
        } => {
            let action = match action.as_str() {
                "deposit" => agricola_core::stored_goods::StoredGoodAction::Deposit { amount },
                "withdraw" => agricola_core::stored_goods::StoredGoodAction::Withdraw { amount },
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "action must be deposit or withdraw",
                    )
                    .into());
                }
            };
            session.apply(
                &store,
                &id,
                Command::UseStoredGood {
                    player,
                    source: serde_json::from_str(&source)?,
                    action,
                },
                cli.viewer,
            )?
        }
        Action::PlacePersonOnCard {
            player,
            worker,
            guest,
            reed_hut,
            card,
            id,
        } => session.apply(
            &store,
            &id,
            Command::PlacePersonOnCard {
                player,
                worker: match (worker, guest, reed_hut) {
                    (Some(index), None, false) => agricola_core::WorkerRef::Family { index },
                    (None, Some(index), false) => agricola_core::WorkerRef::Guest { index },
                    (None, None, true) => agricola_core::WorkerRef::ReedHut,
                    _ => unreachable!("clap requires exactly one person selector"),
                },
                card,
            },
            cli.viewer,
        )?,
        Action::Farm {
            player,
            plan,
            room_costs,
            renovation_cost,
            wood_substitution,
            wood_carver,
            decline_hedge_keeper,
            stone_wood,
            id,
        } => {
            let plan: agricola_core::farm::FarmPlan = serde_json::from_str(&plan)?;
            let room_costs = match room_costs {
                Some(choices) => serde_json::from_str(&choices)?,
                None => match &plan {
                    agricola_core::farm::FarmPlan::Build { rooms, .. } => {
                        vec![agricola_core::cards::RoomCostChoice::Ordinary; rooms.len()]
                    }
                    _ => vec![],
                },
            };
            let wood_substitution = wood_substitution
                .map(|choice| serde_json::from_str(&choice))
                .transpose()?;
            let wood_carver = wood_carver
                .map(|scope| serde_json::from_str(&scope))
                .transpose()?;
            let renovation_cost = renovation_cost
                .map(|choice| serde_json::from_str(&choice))
                .transpose()?;
            let construction_payment = stone_wood
                .map(|covered| session.construction_payment(&id, player, covered))
                .transpose()?;
            session.apply(
                &store,
                &id,
                Command::ChooseFarm {
                    decline_hedge_keeper,
                    construction_payment,
                    wood_substitution,
                    wood_carver,
                    renovation_cost,
                    player,
                    plan,
                    room_costs,
                },
                cli.viewer,
            )?
        }
        Action::Advance { id } => session.apply(&store, &id, Command::Advance, cli.viewer)?,
        Action::ChooseAnimal { player, choice, id } => session.apply(
            &store,
            &id,
            Command::ChooseAnimal {
                player,
                choice: serde_json::from_value(Value::String(choice))?,
            },
            cli.viewer,
        )?,
        Action::ChooseTravelingPlayers { player, id } => session.apply(
            &store,
            &id,
            Command::ChooseTravelingPlayers { player },
            cli.viewer,
        )?,
        Action::ChooseCardActionSpace {
            player,
            choice,
            amount,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseCardActionSpace {
                player,
                choice: if choice == "return_begging" {
                    agricola_core::CardActionSpaceChoice::ReturnBegging {
                        amount: amount.ok_or("return_begging requires --amount")?,
                    }
                } else {
                    if amount.is_some() {
                        return Err("--amount only applies to return_begging".into());
                    }
                    serde_json::from_value(Value::String(choice))?
                },
            },
            cli.viewer,
        )?,
        Action::ChooseFamilyGrowth { player, id } => session.apply(
            &store,
            &id,
            Command::ChooseFamilyGrowth { player },
            cli.viewer,
        )?,
        Action::Housing { player, plan, id } => session.apply(
            &store,
            &id,
            Command::ChooseHousing {
                player,
                plan: serde_json::from_str(&plan)?,
            },
            cli.viewer,
        )?,
        Action::EarlyBreed {
            player,
            offspring,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseEarlyBreeding {
                player,
                offspring: serde_json::from_str(&offspring)?,
            },
            cli.viewer,
        )?,
        Action::Breed {
            player,
            offspring,
            placements,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseBreeding {
                player,
                offspring: serde_json::from_str(&offspring)?,
                placements: serde_json::from_str(&placements)?,
            },
            cli.viewer,
        )?,
        Action::ChooseRandomOccupation { id, player, cost } => session.apply(
            &store,
            &id,
            Command::ChooseRandomOccupation {
                player,
                cost: serde_json::from_str(&cost)?,
            },
            cli.viewer,
        )?,
        Action::UseSchoolhouse { player, id } => {
            session.apply(&store, &id, Command::UseSchoolhouse { player }, cli.viewer)?
        }
        Action::ChooseImprovementReplacement {
            player,
            opportunity_index,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseImprovementReplacement {
                player,
                opportunity_index,
            },
            cli.viewer,
        )?,
        Action::ChooseCard {
            player,
            card,
            cost,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseCard {
                player,
                card: serde_json::from_value(Value::String(card))?,
                cost: serde_json::from_str(&cost)?,
            },
            cli.viewer,
        )?,
        Action::ChooseFenceMarker {
            player,
            source_card,
            space,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseFenceMarker {
                player,
                source_card: serde_json::from_value(Value::String(source_card))?,
                space,
            },
            cli.viewer,
        )?,
        Action::InspectFutureRounds {
            player,
            id,
            source_card,
        } => session.apply(
            &store,
            &id,
            Command::InspectFutureRounds {
                player,
                source_card,
            },
            cli.viewer,
        )?,
        Action::ReorderFutureRounds { player, order, id } => session.apply(
            &store,
            &id,
            Command::ReorderFutureRounds {
                player,
                order: serde_json::from_str(&order)?,
            },
            cli.viewer,
        )?,
        Action::ChooseFutureRoundOrder { player, order, id } => session.apply(
            &store,
            &id,
            Command::ChooseFutureRoundOrder {
                player,
                order: serde_json::from_value(Value::String(order))?,
            },
            cli.viewer,
        )?,
        Action::ChooseGovernor { player, choice, id } => session.apply(
            &store,
            &id,
            Command::ChooseGovernor {
                player,
                choice: serde_json::from_str(&choice)?,
            },
            cli.viewer,
        )?,
        Action::ChooseImmediateCardEffect {
            player,
            source_card,
            option,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseImmediateCardEffect {
                player,
                source_card: serde_json::from_value(Value::String(source_card))?,
                option: serde_json::from_str(&option)?,
            },
            cli.viewer,
        )?,
        Action::ChooseImmediateRemodel {
            player,
            source_card,
            choice,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseImmediateRemodel {
                player,
                source_card: serde_json::from_value(Value::String(source_card))?,
                choice: serde_json::from_str(&choice)?,
            },
            cli.viewer,
        )?,
        Action::ChooseImmediateAnimalPurchase {
            player,
            source_card,
            purchase,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseImmediateAnimalPurchase {
                player,
                source_card: serde_json::from_value(Value::String(source_card))?,
                purchase: serde_json::from_str(&purchase)?,
            },
            cli.viewer,
        )?,
        Action::ChooseCropWithdrawal {
            player,
            source_card,
            source,
            amount,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseCropWithdrawal {
                player,
                source_card: serde_json::from_value(Value::String(source_card))?,
                source: source.as_deref().map(serde_json::from_str).transpose()?,
                amount,
            },
            cli.viewer,
        )?,
        Action::ChooseEffect { player, key, id } => session.apply(
            &store,
            &id,
            Command::ChooseEffect {
                player,
                key: serde_json::from_str(&key)?,
            },
            cli.viewer,
        )?,
        Action::ChooseEffectOption {
            player,
            key,
            option,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseEffectOption {
                player,
                key: serde_json::from_str(&key)?,
                option: serde_json::from_str(&option)?,
            },
            cli.viewer,
        )?,
        Action::ChooseTableConversion {
            player,
            offer,
            accept,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseTableConversion {
                player,
                offer: serde_json::from_str(&offer)?,
                accept,
            },
            cli.viewer,
        )?,
        Action::FinishTiming { player, id } => {
            session.apply(&store, &id, Command::FinishTiming { player }, cli.viewer)?
        }
        Action::ConvertCard {
            player,
            card,
            recipe_index,
            units,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ConvertCard {
                player,
                card: serde_json::from_value(Value::String(card))?,
                recipe_index,
                units,
            },
            cli.viewer,
        )?,
        Action::BeginBake {
            player,
            card,
            recipe_index,
            units,
            id,
        } => session.apply(
            &store,
            &id,
            Command::BeginBake {
                player,
                card: serde_json::from_value(Value::String(card))?,
                recipe_index,
                units,
            },
            cli.viewer,
        )?,
        Action::ConvertCardBatch {
            player,
            selections,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ConvertCardBatch {
                player,
                selections: serde_json::from_str(&selections)?,
            },
            cli.viewer,
        )?,
        Action::BeginBakeBatch {
            player,
            selections,
            id,
        } => session.apply(
            &store,
            &id,
            Command::BeginBakeBatch {
                player,
                selections: serde_json::from_str(&selections)?,
            },
            cli.viewer,
        )?,
        Action::FinishBake { player, id } => {
            session.apply(&store, &id, Command::FinishBake { player }, cli.viewer)?
        }
        Action::Finish { player, id } => {
            session.apply(&store, &id, Command::FinishAction { player }, cli.viewer)?
        }
        Action::ChooseHarvest {
            player,
            receipt,
            choice,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ChooseHarvest {
                player,
                receipt: serde_json::from_str(&receipt)?,
                choice: match choice.as_str() {
                    "keep-vegetable" => agricola_core::HarvestUse::KeepVegetable,
                    "convert-to-food4" => agricola_core::HarvestUse::ConvertToFood4,
                    _ => unreachable!("clap validates harvest choice"),
                },
            },
            cli.viewer,
        )?,
        Action::Feed { player, food, id } => {
            session.apply(&store, &id, Command::Feed { player, food }, cli.viewer)?
        }
        Action::ConvertForcedGrain { player, amount, id } => session.apply(
            &store,
            &id,
            Command::ConvertForcedGrain { player, amount },
            cli.viewer,
        )?,
        Action::FeedWithClay {
            player,
            source,
            worker,
            food,
            id,
        } => session.apply(
            &store,
            &id,
            Command::FeedWithClay {
                player,
                source: serde_json::from_str(&source)?,
                worker: serde_json::from_str(&worker)?,
                food,
            },
            cli.viewer,
        )?,
        Action::ConvertRaw {
            player,
            good,
            amount,
            id,
        } => session.apply(
            &store,
            &id,
            Command::ConvertRaw {
                player,
                good: match good.as_str() {
                    "grain" => Good::Grain,
                    "vegetable" => Good::Vegetable,
                    _ => unreachable!("clap validates the raw conversion good"),
                },
                amount,
            },
            cli.viewer,
        )?,
        Action::Undo { player, id } => {
            session.apply(&store, &id, Command::Undo { player }, cli.viewer)?
        }
        Action::Command { id, json } => {
            session.apply(&store, &id, serde_json::from_str(&json)?, cli.viewer)?
        }
        Action::Auto {
            steps,
            stop_at_work_end,
        } => {
            // Validate the viewer before applying any commands.
            let mut phase = session.observe(cli.viewer)?.phase;
            let mut applied = 0;
            for _ in 0..steps {
                if stop_at_work_end && phase == Phase::WorkPhaseComplete {
                    break;
                }
                let Some(command) = session.game.recommend() else {
                    break;
                };
                let id = session.automatic_id();
                phase = session
                    .apply_command(&store, &id, command, cli.viewer)?
                    .phase;
                applied += 1;
            }
            json!({"commands_applied": applied, "observation": session.observe(cli.viewer)?})
        }
        Action::Serve => {
            serve(&store, &mut session)?;
            return Ok(None);
        }
    };
    Ok(Some(result))
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(Some(result)) => println!("{}", json!({"ok": true, "result": result})),
        Ok(None) => (),
        Err(error) => {
            println!("{}", json!({"ok": false, "error": error.to_string()}));
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn card_action_space_cli_has_only_typed_owner_rewards() {
        for reward in ["goods", "bonus_points"] {
            let cli = Cli::try_parse_from([
                "agricola",
                "choose-card-action-space",
                "--player",
                "0",
                "--choice",
                reward,
                "--id",
                "deposit-1",
            ])
            .unwrap();
            assert!(
                matches!(cli.action, Action::ChooseCardActionSpace { player: 0, choice, .. } if choice == reward)
            );
        }
        assert!(
            Cli::try_parse_from([
                "agricola",
                "choose-card-action-space",
                "--player",
                "0",
                "--choice",
                "3",
                "--id",
                "deposit-1"
            ])
            .is_err()
        );
        assert!(serde_json::from_value::<Command>(json!({"type":"choose_card_action_space", "player":0,"choice":"bonus_points","points":3})).is_err());
    }

    #[test]
    fn chapel_cli_requires_a_bounded_return_amount() {
        for amount in ["0", "2"] {
            let cli = Cli::try_parse_from([
                "agricola",
                "choose-card-action-space",
                "--player",
                "1",
                "--choice",
                "return_begging",
                "--amount",
                amount,
                "--id",
                "chapel-pay",
            ])
            .unwrap();
            assert!(matches!(
                cli.action,
                Action::ChooseCardActionSpace {
                    amount: Some(_),
                    ..
                }
            ));
        }
        for args in [
            vec![
                "agricola",
                "choose-card-action-space",
                "--player",
                "1",
                "--choice",
                "return_begging",
                "--id",
                "pay",
            ],
            vec![
                "agricola",
                "choose-card-action-space",
                "--player",
                "1",
                "--choice",
                "return_begging",
                "--amount",
                "3",
                "--id",
                "pay",
            ],
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
    }

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn table_conversion_cli_requires_an_explicit_source_and_decision() {
        let offer = r#"{"opportunity_event_id":19,"source":{"card":"105015","owner":0,"activation_event_id":17}}"#;
        for accept in ["true", "false"] {
            let cli = Cli::try_parse_from([
                "agricola",
                "choose-table-conversion",
                "--player",
                "2",
                "--offer",
                offer,
                "--accept",
                accept,
                "--id",
                "ball-offer",
            ])
            .unwrap();
            assert!(matches!(
                cli.action,
                Action::ChooseTableConversion { player: 2, accept: choice, .. }
                    if choice == (accept == "true")
            ));
        }
        assert!(
            Cli::try_parse_from([
                "agricola",
                "choose-table-conversion",
                "--player",
                "2",
                "--offer",
                offer,
                "--id",
                "missing-decision",
            ])
            .is_err()
        );
        let mut command = json!({"type":"choose_table_conversion","player":2,
            "offer":serde_json::from_str::<Value>(offer).unwrap(),"accept":false});
        assert!(serde_json::from_value::<Command>(command.clone()).is_ok());
        command["offer"]["bonus_points"] = json!(300);
        assert!(serde_json::from_value::<Command>(command).is_err());
    }

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "agricola-store-test-{}-{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn empty_save() -> Save {
        Save {
            format: SAVE_FORMAT.into(),
            engine_revision: ENGINE_REVISION.into(),
            seed: 42,
            starting_player: 0,
            decks: vec![Deck::E, Deck::I, Deck::K],
            recovery_commands: Vec::new(),
        }
    }

    #[test]
    fn baking_field_cli_parses_forced_grain_conversion() {
        let cli = Cli::try_parse_from([
            "agricola",
            "convert-forced-grain",
            "--player",
            "2",
            "--amount",
            "3",
            "--id",
            "forced-bake",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::ConvertForcedGrain { player: 2, amount: 3, id } if id == "forced-bake"
        ));
    }

    #[test]
    fn gypsy_crock_cli_accepts_strict_simultaneous_recipe_vectors() {
        let selections = r#"[{"card":"101002","recipe_index":0,"units":1},{"card":"101004","recipe_index":4,"units":1}]"#;
        for action in ["convert-card-batch", "begin-bake-batch"] {
            let cli = Cli::try_parse_from([
                "agricola",
                action,
                "--player",
                "0",
                "--selections",
                selections,
                "--id",
                "mixed-conversion",
            ])
            .unwrap();
            let text = match cli.action {
                Action::ConvertCardBatch { selections, .. }
                | Action::BeginBakeBatch { selections, .. } => selections,
                _ => panic!("wrong action"),
            };
            let selected: Vec<agricola_core::CardConversionSelection> =
                serde_json::from_str(&text).unwrap();
            assert_eq!(selected.len(), 2);
            assert_eq!(selected[1].recipe_index, 4);
        }
        assert!(
            serde_json::from_str::<Vec<agricola_core::CardConversionSelection>>(
                r#"[{"card":"101004","recipe_index":0,"units":1,"output":{"food":9}}]"#
            )
            .is_err()
        );
    }

    #[test]
    fn movement_cli_requires_a_canonical_source_and_parses_family_index() {
        let cli = Cli::try_parse_from([
            "agricola",
            "move-family",
            "--player",
            "0",
            "--worker",
            "1",
            "--source",
            "101269",
            "--space",
            "grain_seeds",
            "--id",
            "move-1",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::MoveFamily { player: 0, worker: 1, source, .. }
                if source == agricola_core::cards::CardId::Acrobat
        ));
        assert!(
            Cli::try_parse_from([
                "agricola",
                "move-family",
                "--player",
                "0",
                "--worker",
                "1",
                "--source",
                "269",
                "--space",
                "grain_seeds",
                "--id",
                "move-1"
            ])
            .is_err()
        );
        assert!(matches!(
            Cli::try_parse_from([
                "agricola",
                "finish-work-movements",
                "--player",
                "0",
                "--id",
                "decline-1"
            ])
            .unwrap()
            .action,
            Action::FinishWorkMovements { player: 0, .. }
        ));
    }

    #[test]
    fn person_card_cli_requires_one_person_selector_and_a_canonical_card() {
        for (selector, expected) in [
            (
                vec!["--worker", "1"],
                agricola_core::WorkerRef::Family { index: 1 },
            ),
            (
                vec!["--guest", "1"],
                agricola_core::WorkerRef::Guest { index: 1 },
            ),
            (vec!["--reed-hut"], agricola_core::WorkerRef::ReedHut),
        ] {
            let mut arguments = vec![
                "agricola",
                "place-person-on-card",
                "--player",
                "0",
                "--card",
                "105009",
                "--id",
                "sing",
            ];
            arguments.extend(selector);
            let cli = Cli::try_parse_from(arguments).unwrap();
            let Action::PlacePersonOnCard {
                player,
                worker,
                guest,
                reed_hut,
                card,
                id,
            } = cli.action
            else {
                panic!("person card command");
            };
            assert_eq!(player, 0);
            assert_eq!(card, CardId::FamilySingers);
            assert_eq!(id, "sing");
            assert_eq!(
                match (worker, guest, reed_hut) {
                    (Some(index), None, false) => agricola_core::WorkerRef::Family { index },
                    (None, Some(index), false) => agricola_core::WorkerRef::Guest { index },
                    (None, None, true) => agricola_core::WorkerRef::ReedHut,
                    _ => panic!("exactly one person selector"),
                },
                expected
            );
            let command: Command = serde_json::from_value(json!({
                "type":"place_person_on_card", "player":0, "worker":expected, "card":"105009"
            }))
            .unwrap();
            assert_eq!(
                command,
                Command::PlacePersonOnCard {
                    player: 0,
                    worker: expected,
                    card
                }
            );
        }
        for selectors in [
            vec![],
            vec!["--worker", "1", "--guest", "1"],
            vec!["--worker", "1", "--reed-hut"],
            vec!["--guest", "1", "--reed-hut"],
        ] {
            let mut arguments = vec![
                "agricola",
                "place-person-on-card",
                "--player",
                "0",
                "--card",
                "105009",
                "--id",
                "invalid-person",
            ];
            arguments.extend(selectors);
            assert!(Cli::try_parse_from(arguments).is_err());
        }
        for invalid in ["9", "family-singers", "105999"] {
            assert!(
                Cli::try_parse_from([
                    "agricola",
                    "place-person-on-card",
                    "--player",
                    "0",
                    "--worker",
                    "1",
                    "--card",
                    invalid,
                    "--id",
                    "invalid-card",
                ])
                .is_err()
            );
        }
        for invalid in [
            json!({"type":"place_person_on_card","player":0,"worker":1,"card":"105009"}),
            json!({"type":"place_person_on_card","player":0,"worker":{"kind":"guest","index":1},"card":"105009","bonus_points":9}),
            json!({"type":"place_person_on_card","player":0,"worker":{"kind":"guest"},"card":"105009"}),
            json!({"type":"place_person_on_card","player":0,"worker":{"kind":"reed_hut","index":1},"card":"105009"}),
        ] {
            assert!(serde_json::from_value::<Command>(invalid).is_err());
        }
    }

    #[test]
    fn guest_cli_parses_separate_person_index() {
        let cli = Cli::try_parse_from([
            "agricola",
            "place-guest",
            "--player",
            "0",
            "--guest",
            "2",
            "--space",
            "day_laborer",
            "--id",
            "guest-2",
        ])
        .unwrap();
        assert!(
            matches!(cli.action, Action::PlaceGuest { player: 0, guest: 2, ref space, ref id } if space == "day_laborer" && id == "guest-2")
        );
    }

    #[test]
    fn delayed_guest_cli_requires_an_explicit_true_or_false() {
        for use_guest in [false, true] {
            let value = use_guest.to_string();
            let cli = Cli::try_parse_from([
                "agricola",
                "choose-delayed-guest",
                "--player",
                "2",
                "--guest",
                "1",
                "--use-guest",
                &value,
                "--id",
                "guest-choice",
            ])
            .unwrap();
            assert!(matches!(
                cli.action,
                Action::ChooseDelayedGuest { player: 2, guest: 1, use_guest: choice, .. }
                    if choice == use_guest
            ));
        }
        for args in [
            vec![
                "agricola",
                "choose-delayed-guest",
                "--player",
                "2",
                "--guest",
                "1",
                "--id",
                "missing-choice",
            ],
            vec![
                "agricola",
                "choose-delayed-guest",
                "--player",
                "2",
                "--guest",
                "1",
                "--use-guest",
                "yes",
                "--id",
                "invalid-choice",
            ],
            vec![
                "agricola",
                "choose-delayed-guest",
                "--player",
                "2",
                "--guest",
                "1",
                "--use-guest",
                "--id",
                "missing-value",
            ],
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
    }

    #[test]
    fn personal_return_cli_accepts_resources_and_rejects_food() {
        let args = [
            "agricola",
            "return-personal-good",
            "--player",
            "0",
            "--source",
            r#"{"kind":"physical","source":{"owner":0,"card":"108045","activation_event_id":42}}"#,
            "--good",
            "grain",
            "--amount",
            "3",
            "--id",
            "return-grain",
        ];
        let cli = Cli::try_parse_from(args).unwrap();
        let Action::ReturnPersonalGood {
            source,
            good,
            amount,
            ..
        } = cli.action
        else {
            panic!("expected a personal resource return");
        };
        let _: agricola_core::occupation_sources::RuleSource =
            serde_json::from_str(&source).unwrap();
        assert_eq!(
            serde_json::from_value::<Good>(Value::String(good)).unwrap(),
            Good::Grain
        );
        assert_eq!(amount, 3);
        let mut invalid = args;
        invalid[7] = "food";
        assert!(Cli::try_parse_from(invalid).is_err());
    }

    #[test]
    fn stored_good_command_requires_source_and_strict_deposit_or_withdrawal() {
        let raw = serde_json::json!({"type":"use_stored_good","player":0,"source":{"card":"107007","owner":0,"event_id":91,"round":2},"action":{"type":"withdraw","amount":2}});
        assert!(matches!(
            serde_json::from_value::<Command>(raw.clone()).unwrap(),
            Command::UseStoredGood {
                player: 0,
                action: agricola_core::stored_goods::StoredGoodAction::Withdraw { amount: 2 },
                ..
            }
        ));
        let mut missing = raw.clone();
        missing.as_object_mut().unwrap().remove("source");
        assert!(serde_json::from_value::<Command>(missing).is_err());
        let mut extra = raw;
        extra["action"]["good"] = serde_json::json!("food");
        assert!(serde_json::from_value::<Command>(extra).is_err());
        let cli = Cli::try_parse_from([
            "agricola",
            "stored-good",
            "--player",
            "0",
            "--source",
            r#"{"card":"107007","owner":0,"event_id":91,"round":2}"#,
            "--action",
            "withdraw",
            "--amount",
            "2",
            "--id",
            "withdraw",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::StoredGood {
                player: 0,
                amount: 2,
                ..
            }
        ));
    }

    #[test]
    fn corn_sale_commands_use_strict_actual_attempt_refs() {
        let json = r#"{"type":"offer_grain","player":1,"sale":{"attempt_event_id":12,"source_card":"101239","activation_event_id":5},"buy":true}"#;
        let cli =
            Cli::try_parse_from(["agricola", "command", "--id", "bid", "--json", json]).unwrap();
        let Action::Command { json, .. } = cli.action else {
            panic!("structured command expected")
        };
        assert!(matches!(
            serde_json::from_str::<Command>(&json).unwrap(),
            Command::OfferGrain {
                player: 1,
                buy: true,
                ..
            }
        ));
        let mut raw: Value = serde_json::from_str(&json).unwrap();
        raw["amount"] = json!(2);
        assert!(serde_json::from_value::<Command>(raw).is_err());
        let mut raw: Value = serde_json::from_str(&json).unwrap();
        raw["sale"]["owner"] = json!(0);
        assert!(serde_json::from_value::<Command>(raw).is_err());
    }

    #[test]
    fn private_round_cli_requires_source_card_and_parses_frozen_access() {
        assert!(
            Cli::try_parse_from([
                "agricola",
                "inspect-future-rounds",
                "--player",
                "2",
                "--id",
                "missing-source",
            ])
            .is_err()
        );
        assert!(
            serde_json::from_value::<Command>(json!({"type":"inspect_future_rounds", "player":2}))
                .is_err()
        );
        let cli = Cli::try_parse_from([
            "agricola",
            "inspect-future-rounds",
            "--source-card",
            "107006",
            "--player",
            "2",
            "--id",
            "inspect-1",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::InspectFutureRounds {
                player: 2,
                source_card: CardId::Seeress,
                ..
            }
        ));
        let quote = r#"{"expected":{"source":{"kind":"physical","source":{"card":"107006","owner":2,"activation_event_id":9}},"round":1,"access":"first_three_order","schedule":[{"round":2,"space":"sheep"},{"round":3,"space":"fences"},{"round":4,"space":"sow_and_bake"}]},"positions":[4,3,2]}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "reorder-future-rounds",
            "--player",
            "2",
            "--order",
            quote,
            "--id",
            "order-1",
        ])
        .unwrap();
        let Action::ReorderFutureRounds { player, order, .. } = cli.action else {
            panic!("expected private round permutation");
        };
        let command = Command::ReorderFutureRounds {
            player,
            order: serde_json::from_str(&order).unwrap(),
        };
        assert_eq!(
            serde_json::from_value::<Command>(serde_json::to_value(&command).unwrap()).unwrap(),
            command
        );
        let mut missing_access = serde_json::to_value(&command).unwrap();
        missing_access["order"]["expected"]
            .as_object_mut()
            .unwrap()
            .remove("access");
        assert!(serde_json::from_value::<Command>(missing_access).is_err());
        let mut invalid = serde_json::to_value(command).unwrap();
        invalid["order"]["unknown"] = json!(true);
        assert!(serde_json::from_value::<Command>(invalid).is_err());
    }

    #[test]
    fn chamberlain_cli_parses_semantic_order_and_rejects_unknown_orders() {
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-future-round-order",
            "--player",
            "2",
            "--order",
            "growth_then_plow",
            "--id",
            "order-1",
        ])
        .unwrap();
        let Action::ChooseFutureRoundOrder { player, order, .. } = cli.action else {
            panic!("expected Chamberlain order");
        };
        assert_eq!(player, 2);
        let parsed: agricola_core::future_rounds::StageFiveOrder =
            serde_json::from_value(Value::String(order)).unwrap();
        assert_eq!(
            parsed,
            agricola_core::future_rounds::StageFiveOrder::GrowthThenPlow
        );
        assert!(
            Cli::try_parse_from([
                "agricola",
                "choose-future-round-order",
                "--player",
                "2",
                "--order",
                "invalid",
                "--id",
                "order-1",
            ])
            .is_err()
        );
        let command = Command::ChooseFutureRoundOrder {
            player,
            order: parsed,
        };
        let encoded = serde_json::to_string(&command).unwrap();
        assert_eq!(serde_json::from_str::<Command>(&encoded).unwrap(), command);
        assert!(serde_json::from_str::<Command>(
            r#"{"type":"choose_future_round_order","player":2,"order":"growth_then_plow","schedule":[]}"#
        ).is_err());
    }

    #[test]
    fn manufacturer_cli_cost_input_preserves_mixed_quantities() {
        let request = r#"{"kind":"resource_reduction","base":{"kind":"resources"},"goods":{"wood":1,"stone":1}}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-card",
            "--player",
            "0",
            "--id",
            "workshop",
            "--card",
            "101007",
            "--cost",
            request,
        ])
        .unwrap();
        let Action::ChooseCard { cost, .. } = cli.action else {
            panic!("card command");
        };
        let choice: agricola_core::cards::CostChoice = serde_json::from_str(&cost).unwrap();
        assert_eq!(
            serde_json::to_value(choice).unwrap(),
            serde_json::from_str::<Value>(request).unwrap()
        );
        assert!(
            serde_json::from_str::<agricola_core::cards::CostChoice>(
                r#"{"kind":"resource_reduction","good":"wood"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn reed_hut_cli_has_typed_placement_and_admission_choices() {
        let cli = Cli::try_parse_from([
            "agricola",
            "place-reed-hut",
            "--player",
            "0",
            "--space",
            "plow_field",
            "--id",
            "hut-person",
        ])
        .unwrap();
        assert!(
            matches!(cli.action,Action::PlaceReedHut{player:0,ref space,..} if space=="plow_field")
        );
        let backyard = Cli::try_parse_from([
            "agricola",
            "family-growth-destination",
            "--player",
            "0",
            "--destination",
            "backyard",
            "--corner",
            "6",
            "--id",
            "backyard-admission",
        ])
        .unwrap();
        assert!(matches!(
            backyard.action,
            Action::FamilyGrowthDestination {
                player: 0,
                corner: Some(6),
                ..
            }
        ));
        for destination in [
            "supply",
            "reed-hut-resident",
            "field-shelter",
            "field-shelter-reed-hut",
            "country-doctor",
            "country-doctor-reed-hut",
        ] {
            let cli = Cli::try_parse_from([
                "agricola",
                "family-growth-destination",
                "--player",
                "0",
                "--destination",
                destination,
                "--id",
                "hut-admission",
            ])
            .unwrap();
            assert!(matches!(
                cli.action,
                Action::FamilyGrowthDestination { player: 0, .. }
            ));
        }
        assert!(
            Cli::try_parse_from([
                "agricola",
                "family-growth-destination",
                "--player",
                "0",
                "--destination",
                "guest",
                "--id",
                "bad"
            ])
            .is_err()
        );
    }

    #[test]
    fn schoolhouse_cli_requires_a_player_and_command_id() {
        let cli = Cli::try_parse_from([
            "agricola",
            "use-schoolhouse",
            "--player",
            "2",
            "--id",
            "school-choice",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::UseSchoolhouse { player: 2, ref id } if id == "school-choice"
        ));
        for arguments in [
            vec!["agricola", "use-schoolhouse", "--id", "school-choice"],
            vec!["agricola", "use-schoolhouse", "--player", "2"],
            vec![
                "agricola",
                "use-schoolhouse",
                "--player",
                "2",
                "--id",
                "school-choice",
                "--source-card",
                "107014",
            ],
        ] {
            assert!(Cli::try_parse_from(arguments).is_err());
        }
        assert_eq!(
            serde_json::from_value::<Command>(json!({"type":"use_schoolhouse","player":2}))
                .unwrap(),
            Command::UseSchoolhouse { player: 2 }
        );
        assert!(
            serde_json::from_value::<Command>(json!({
                "type":"use_schoolhouse", "player":2, "source_card":"107004"
            }))
            .is_err()
        );
    }

    #[test]
    fn traveling_salesman_cli_preserves_original_opportunity_index() {
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-improvement-replacement",
            "--player",
            "0",
            "--opportunity-index",
            "1",
            "--id",
            "replace-tail",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 1,
                ..
            }
        ));
        let text = r#"{"type":"choose_improvement_replacement","player":0,"opportunity_index":1}"#;
        let command: Command = serde_json::from_str(text).unwrap();
        assert_eq!(
            command,
            Command::ChooseImprovementReplacement {
                player: 0,
                opportunity_index: 1
            }
        );
        assert!(serde_json::from_str::<Command>(
            r#"{"type":"choose_improvement_replacement","player":0,"opportunity_index":1,"food":0}"#
        ).is_err());
    }

    #[test]
    fn emergency_housing_cli_preserves_the_shared_farm_movement_option() {
        let key = r#"{"kind":"ability","instance_id":7,"ability_index":0}"#;
        let option = r#"{"kind":"farm_card_movement","movement":{"kind":"convert_stable_to_family_room","cell":2}}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            key,
            "--option",
            option,
            "--id",
            "housing-convert",
        ])
        .unwrap();
        let Action::ChooseEffectOption {
            player,
            key: parsed_key,
            option: parsed_option,
            ..
        } = cli.action
        else {
            panic!("shared effect option command")
        };
        let command = Command::ChooseEffectOption {
            player,
            key: serde_json::from_str(&parsed_key).unwrap(),
            option: serde_json::from_str(&parsed_option).unwrap(),
        };
        let encoded = serde_json::to_value(command).unwrap();
        assert_eq!(encoded["key"], serde_json::from_str::<Value>(key).unwrap());
        assert_eq!(
            encoded["option"],
            serde_json::from_str::<Value>(option).unwrap()
        );
        for invalid in [
            r#"{"kind":"farm_card_movement","movement":{"kind":"convert_stable_to_family_room","cell":15}}"#,
            r#"{"kind":"farm_card_movement","movement":{"kind":"convert_stable_to_family_room","cell":2,"rooms":[2]}}"#,
        ] {
            assert!(serde_json::from_str::<agricola_core::EffectOption>(invalid).is_err());
        }
    }

    #[test]
    fn robber_cli_preserves_actual_source_and_rejects_other_goods() {
        let source =
            r#"{"kind":"physical","source":{"owner":0,"card":"107011","activation_event_id":9}}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "skip-work-turn",
            "--player",
            "0",
            "--source",
            source,
            "--good",
            "wood",
            "--id",
            "skip-1",
        ])
        .unwrap();
        let Action::SkipWorkTurn {
            player,
            source: parsed,
            good,
            id,
        } = cli.action
        else {
            panic!("real turn skip")
        };
        assert_eq!(player, 0);
        assert_eq!(parsed, source);
        assert_eq!(good, "wood");
        assert_eq!(id, "skip-1");
        let command = Command::SkipWorkTurn {
            player,
            source: serde_json::from_str(&parsed).unwrap(),
            good: Good::Wood,
        };
        assert_eq!(
            serde_json::to_value(&command).unwrap()["source"],
            serde_json::from_str::<Value>(source).unwrap()
        );
        assert_eq!(
            serde_json::from_value::<Command>(serde_json::to_value(&command).unwrap()).unwrap(),
            command
        );
        assert!(
            Cli::try_parse_from([
                "agricola",
                "skip-work-turn",
                "--player",
                "0",
                "--source",
                source,
                "--good",
                "stone",
                "--id",
                "bad",
            ])
            .is_err()
        );
        for invalid in [
            json!({"kind":"physical","source":{"owner":0,"card":"107011"}}),
            json!({"kind":"physical","source":{"owner":0,"card":"107011","activation_event_id":9,"good":"wood"}}),
            json!({"kind":"physical","source":{"owner":0,"card":"107011","activation_event_id":"9"}}),
            json!({"owner":0,"card":"107011","round":1,"event_id":9}),
        ] {
            assert!(
                serde_json::from_value::<Command>(json!({
                    "type":"skip_work_turn", "player":0, "source":invalid, "good":"wood"
                }))
                .is_err()
            );
        }
    }
    #[test]
    fn governor_cli_retains_strict_positional_choices_and_costs() {
        for choice in [
            json!({"kind":"keep","positions":[0,2]}),
            json!({"kind":"play","position":1,"cost":{"kind":"resources"}}),
        ] {
            let text = choice.to_string();
            let cli = Cli::try_parse_from([
                "agricola",
                "choose-governor",
                "--player",
                "0",
                "--choice",
                &text,
                "--id",
                "governor-choice",
            ])
            .unwrap();
            let Action::ChooseGovernor {
                player,
                choice: parsed,
                id,
            } = cli.action
            else {
                panic!("Governor choice was not parsed")
            };
            assert_eq!(player, 0);
            assert_eq!(id, "governor-choice");
            let command = Command::ChooseGovernor {
                player,
                choice: serde_json::from_str(&parsed).unwrap(),
            };
            assert_eq!(serde_json::to_value(command).unwrap()["choice"], choice);
        }
        for choice in [
            json!({"kind":"keep","positions":[0,1],"source_card":"107001"}),
            json!({"kind":"keep","positions":[0,-1]}),
            json!({"kind":"play","position":0}),
            json!({"kind":"play","position":0,"cost":{"kind":"resources","food":0}}),
            json!({"kind":"play","position":0,"card":"101172","cost":{"kind":"resources"}}),
        ] {
            assert!(
                serde_json::from_value::<Command>(json!({
                    "type":"choose_governor","player":0,"choice":choice
                }))
                .is_err()
            );
        }
    }
    #[test]
    fn hunger_wall_cli_preserves_the_exact_source_person_and_food_payment() {
        for worker in [
            json!({"kind":"family","index":1}),
            json!({"kind":"guest","index":2}),
            json!({"kind":"reed_hut"}),
        ] {
            let source = json!({"owner":3,"card":"107023","activation_event_id":71});
            let cli = Cli::try_parse_from([
                "agricola",
                "feed-with-clay",
                "--player",
                "4",
                "--source",
                &source.to_string(),
                "--worker",
                &worker.to_string(),
                "--food",
                "2",
                "--id",
                "exact-clay-feed",
            ])
            .unwrap();
            let Action::FeedWithClay {
                player,
                source: parsed_source,
                worker: parsed_worker,
                food,
                id,
            } = cli.action
            else {
                panic!("clay feeding action")
            };
            let command = Command::FeedWithClay {
                player,
                source: serde_json::from_str(&parsed_source).unwrap(),
                worker: serde_json::from_str(&parsed_worker).unwrap(),
                food,
            };
            assert_eq!(id, "exact-clay-feed");
            assert_eq!(
                serde_json::to_value(command).unwrap(),
                json!({"type":"feed_with_clay","player":4,"source":source,"worker":worker,"food":2})
            );
        }
    }

    #[test]
    fn save_header_rejects_previous_formats() {
        let current = empty_save();
        assert_eq!(current.format, "agricola-cli-v239");
        current.reconstruct().unwrap();
        for revision in [
            agricola_core::LEGACY_RULES_REVISION,
            "card-batch-272-v2",
            "card-batch-272-v3",
        ] {
            let mut legacy = empty_save();
            legacy.engine_revision = revision.into();
            legacy.recovery_commands.push(RecoveryCommand {
                id: "first-placement".into(),
                source: CommandSource::Human,
                command: Command::Place {
                    player: 0,
                    worker: 0,
                    space: "forest".into(),
                },
            });
            legacy.reconstruct().unwrap();
        }
        let mut unknown = empty_save();
        unknown.engine_revision = "future-rules".into();
        let error = unknown.reconstruct().unwrap_err();
        assert_eq!(
            error.downcast_ref::<RuleError>(),
            Some(&RuleError::UnsupportedRulesRevision("future-rules".into()))
        );
        for version in [0_u32, 237, 238, 240, u32::MAX] {
            let mut old = empty_save();
            old.format = format!("agricola-cli-v{version}");
            assert!(old.reconstruct().is_err());
        }
    }

    #[test]
    fn auction_cli_preserves_private_food_bid_and_scheduled_reference() {
        let cli = Cli::try_parse_from([
            "agricola",
            "bid-auction",
            "--player",
            "2",
            "--auction",
            "{\"reservation_id\":7}",
            "--food",
            "3",
            "--id",
            "bid-2",
        ])
        .unwrap();
        let Action::BidAuction {
            player,
            auction,
            food,
            id,
        } = cli.action
        else {
            panic!("auction command");
        };
        assert_eq!((player, food, id.as_str()), (2, 3, "bid-2"));
        let command = Command::BidAuction {
            player,
            auction: serde_json::from_str(&auction).unwrap(),
            food,
        };
        assert_eq!(
            serde_json::from_value::<Command>(serde_json::to_value(&command).unwrap()).unwrap(),
            command
        );
        assert!(
            Cli::try_parse_from([
                "agricola",
                "bid-auction",
                "--player",
                "2",
                "--auction",
                "{\"reservation_id\":7}",
                "--food",
                "-1",
                "--id",
                "bad"
            ])
            .is_err()
        );
    }

    #[test]
    fn vineyard_cli_preserves_food_crop_and_exact_card_site() {
        let cli = Cli::try_parse_from(["agricola", "farm", "--player", "0", "--plan", r#"{"type":"sow","plantings":[{"site":{"kind":"card","card":"105021","slot":2},"crop":"food"}]}"#, "--id", "vineyard-sow"]).unwrap();
        let Action::Farm { plan, .. } = cli.action else {
            panic!("farm command")
        };
        let plan: agricola_core::farm::FarmPlan = serde_json::from_str(&plan).unwrap();
        let encoded = serde_json::to_value(plan).unwrap();
        assert_eq!(encoded["plantings"][0]["crop"], "food");
        assert_eq!(
            encoded["plantings"][0]["site"],
            serde_json::json!({"kind":"card","card":"105021","slot":2})
        );
        assert!(serde_json::from_str::<agricola_core::farm::FarmPlan>(r#"{"type":"sow","plantings":[{"site":{"kind":"card","card":"105021","slot":2},"crop":"foods"}]}"#).is_err());
    }

    #[test]
    fn card_crop_cli_parses_card_sow_and_exact_harvest_receipt() {
        let receipt = r#"{"source":{"kind":"card","card":"101047","activation_event_id":3,"stack":1},"harvest_event_id":5}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-harvest",
            "--player",
            "0",
            "--receipt",
            receipt,
            "--choice",
            "convert-to-food4",
            "--id",
            "fresh-harvest",
        ])
        .unwrap();
        let Action::ChooseHarvest {
            receipt: parsed,
            choice,
            ..
        } = cli.action
        else {
            panic!("harvest choice was not parsed")
        };
        assert_eq!(choice, "convert-to-food4");
        let reference: agricola_core::HarvestReceiptRef = serde_json::from_str(&parsed).unwrap();
        assert_eq!(reference.harvest_event_id, 5);
        let cli = Cli::try_parse_from(["agricola", "farm", "--player", "0", "--plan", r#"{"type":"sow","plantings":[{"site":{"kind":"card","card":"101018"},"crop":"vegetable"}]}"#, "--id", "card-sow"]).unwrap();
        let Action::Farm { plan, .. } = cli.action else {
            panic!("farm choice was not parsed")
        };
        assert!(
            matches!(serde_json::from_str::<agricola_core::farm::FarmPlan>(&plan).unwrap(), agricola_core::farm::FarmPlan::Sow { plantings } if plantings.len() == 1)
        );
    }

    #[test]
    fn action_plough_cli_parses_one_selected_card_source() {
        let cli = Cli::try_parse_from([
            "agricola",
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"plow","cells":[2,3,4],"source":{"kind":"card","card":"101061"}}"#,
            "--id",
            "selected-plough",
        ])
        .unwrap();
        let Action::Farm { plan, .. } = cli.action else {
            panic!("farm choice was not parsed");
        };
        let parsed: agricola_core::farm::FarmPlan = serde_json::from_str(&plan).unwrap();
        assert!(matches!(parsed, agricola_core::farm::FarmPlan::Plow {
            source: agricola_core::PlowSource::Card { card: agricola_core::cards::CardId::RidingPlough },
            cells,
        } if cells.len() == 3));
    }

    #[test]
    fn farm_cli_can_decline_hedge_keeper_for_a_later_fence_operation() {
        let args = [
            "agricola",
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"fence","edges":[2,7,22,23]}"#,
            "--id",
            "reserve-hedge-keeper",
        ];
        for decline in [false, true] {
            let mut args = args.to_vec();
            if decline {
                args.push("--decline-hedge-keeper");
            }
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(
                matches!(cli.action, Action::Farm { decline_hedge_keeper, .. } if decline_hedge_keeper == decline)
            );
        }
    }

    #[test]
    fn wood_carver_cli_accepts_explicit_strict_farm_scopes() {
        use agricola_core::wood_carver::FarmDiscount;
        for (text, expected) in [
            (
                r#"{"kind":"room","cell":2}"#,
                FarmDiscount::Room {
                    cell: agricola_core::farm::CellId::new(2, 0).unwrap(),
                },
            ),
            (r#"{"kind":"stables"}"#, FarmDiscount::Stables {}),
            (r#"{"kind":"fences"}"#, FarmDiscount::Fences {}),
        ] {
            let cli = Cli::try_parse_from([
                "agricola",
                "farm",
                "--player",
                "0",
                "--plan",
                r#"{"type":"build","rooms":[],"stables":[2]}"#,
                "--wood-carver",
                text,
                "--id",
                "carver-scope",
            ])
            .unwrap();
            let Action::Farm {
                wood_carver: Some(selected),
                ..
            } = cli.action
            else {
                panic!("missing Wood Carver farm scope");
            };
            assert_eq!(
                serde_json::from_str::<FarmDiscount>(&selected).unwrap(),
                expected
            );
        }
        for malformed in [
            r#"{"kind":"stables","cell":2}"#,
            r#"{"kind":"fences","amount":1}"#,
            r#"{"kind":"room","cell":2,"amount":1}"#,
            r#"{"kind":"room"}"#,
        ] {
            assert!(serde_json::from_str::<FarmDiscount>(malformed).is_err());
        }
    }

    #[test]
    fn stonepiler_cli_selects_positive_construction_wood_coverage() {
        let cli = Cli::try_parse_from([
            "agricola",
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"build","rooms":[],"stables":[2]}"#,
            "--stone-wood",
            "2",
            "--id",
            "stone-stable",
        ])
        .unwrap();
        assert!(matches!(
            cli.action,
            Action::Farm {
                stone_wood: Some(2),
                ..
            }
        ));
    }

    #[test]
    fn improvement_grant_cli_preserves_the_declared_branch_and_supply_fee() {
        let json = r#"{"kind":"grant_action","action":{"kind":"after_paying_supply","payment":{"food":1},"action":{"kind":"play_improvement","opportunity":{"kind":"minor"},"required_printed_resource":null}}}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-effect-option",
            "--player",
            "0",
            "--key",
            r#"{"kind":"ability","instance_id":1,"ability_index":0}"#,
            "--option",
            json,
            "--id",
            "minor-grant",
        ])
        .unwrap();
        let Action::ChooseEffectOption { option, .. } = cli.action else {
            panic!("typed improvement option was not parsed");
        };
        let parsed: agricola_core::EffectOption = serde_json::from_str(&option).unwrap();
        assert!(
            matches!(parsed,agricola_core::EffectOption::GrantAction { action:agricola_core::cards::GrantedAction::AfterPayingSupply { payment, action } } if payment==[(agricola_core::Good::Food,1)].into() && matches!(*action,agricola_core::cards::GrantedAction::PlayImprovement { opportunity:agricola_core::cards::ImprovementOpportunity::Minor, required_printed_resource:None }))
        );
    }

    #[test]
    fn room_bases_cli_accepts_ordered_json_room_choices() {
        let choices = r#"[{"kind":"card","card":"101218"},{"kind":"ordinary"}]"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"build","rooms":[2,3],"stables":[]}"#,
            "--room-costs",
            choices,
            "--id",
            "room-choice",
        ])
        .unwrap();
        let Action::Farm {
            room_costs: Some(selected),
            ..
        } = cli.action
        else {
            panic!("farm choice was not parsed");
        };
        assert_eq!(
            serde_json::from_str::<Vec<agricola_core::cards::RoomCostChoice>>(&selected).unwrap(),
            vec![
                agricola_core::cards::RoomCostChoice::Card {
                    card: agricola_core::cards::CardId::Carpenter
                },
                agricola_core::cards::RoomCostChoice::Ordinary
            ]
        );
    }

    #[test]
    fn stonepiler_retry_uses_recorded_source_after_it_expires() {
        use agricola_core::occupation_sources::{
            BorrowedRuleSource, PhysicalRuleSource, RuleSource,
        };
        use std::num::NonZeroU32;

        let source = RuleSource::Borrowed {
            source: BorrowedRuleSource {
                jack: PhysicalRuleSource {
                    card: CardId::JackOfAllTrades,
                    owner: 0,
                    activation_event_id: 1,
                },
                copied: PhysicalRuleSource {
                    card: CardId::Stonepiler,
                    owner: 1,
                    activation_event_id: 2,
                },
                event_id: 3,
            },
        };
        let payment = agricola_core::ConstructionPayment {
            source,
            covered_wood: NonZeroU32::new(2).unwrap(),
        };
        let mut save = empty_save();
        let game = save.reconstruct().unwrap();
        save.recovery_commands.push(RecoveryCommand {
            id: "stone-stable".into(),
            source: CommandSource::Human,
            command: Command::ChooseFarm {
                wood_substitution: None,
                player: 0,
                plan: agricola_core::farm::FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![agricola_core::farm::CellId::new(2, 0).unwrap()],
                },
                room_costs: vec![],
                wood_carver: None,
                decline_hedge_keeper: false,
                renovation_cost: None,
                construction_payment: Some(payment),
            },
        });
        let save: Save = serde_json::from_slice(&serde_json::to_vec(&save).unwrap()).unwrap();
        let mut session = Session {
            save,
            game,
            source: CommandSource::Human,
        };
        assert!(session.game.construction_payment(0, 2).is_err());
        assert_eq!(
            session.construction_payment("stone-stable", 0, 2).unwrap(),
            payment
        );
        assert!(session.construction_payment("new-id", 0, 2).is_err());
        for (player, covered) in [(1, 2), (0, 1), (0, 0)] {
            assert!(matches!(
                session
                    .construction_payment("stone-stable", player, covered)
                    .unwrap_err()
                    .downcast_ref::<RuleError>(),
                Some(RuleError::CommandIdConflict(_))
            ));
        }
        session.source = CommandSource::Bot;
        assert!(matches!(
            session
                .construction_payment("stone-stable", 0, 2)
                .unwrap_err()
                .downcast_ref::<RuleError>(),
            Some(RuleError::CommandIdConflict(_))
        ));
    }

    #[test]
    fn post_rename_failure_keeps_session_aligned_with_disk_and_retry_idempotent() {
        let directory = TestDirectory::new();
        let mut store = Store::open(&directory.0.join("game.json"), false).unwrap();
        store.write(&empty_save(), true).unwrap();
        let mut session = Session::load(&store, CommandSource::Human).unwrap();
        let command = Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        };
        store.fail_directory_sync = true;
        let error = session
            .apply(&store, "place-1", command.clone(), 0)
            .unwrap_err();
        assert!(error.is::<CommittedButNotSynced>());
        assert_eq!(
            session.game,
            Session::load(&store, CommandSource::Human).unwrap().game
        );
        store.fail_directory_sync = false;
        session.apply(&store, "place-1", command, 0).unwrap();
        assert_eq!(store.load().unwrap().recovery_commands.len(), 1);
        session
            .apply(&store, "advance-1", Command::Advance, 0)
            .unwrap();
        assert_eq!(store.load().unwrap().recovery_commands.len(), 2);
        assert_eq!(
            session.game,
            Session::load(&store, CommandSource::Human).unwrap().game
        );
    }

    #[test]
    fn save_size_limit_includes_trailing_newline() {
        let directory = TestDirectory::new();
        let store = Store::open(&directory.0.join("game.json"), false).unwrap();
        let mut save = empty_save();
        save.recovery_commands.push(RecoveryCommand {
            id: String::new(),
            command: Command::Advance,
            source: CommandSource::Human,
        });
        let overhead = serde_json::to_vec_pretty(&save).unwrap().len() + 1;
        save.recovery_commands[0].id = "a".repeat(MAX_SAVE_BYTES as usize - overhead);
        store.write(&save, true).unwrap();
        assert_eq!(fs::metadata(&store.path).unwrap().len(), MAX_SAVE_BYTES);
        assert_eq!(
            store.load().unwrap().recovery_commands[0].id.len(),
            save.recovery_commands[0].id.len()
        );
        save.recovery_commands[0].id.push('a');
        assert!(store.write(&save, false).is_err());
        assert_eq!(fs::metadata(&store.path).unwrap().len(), MAX_SAVE_BYTES);
    }

    #[test]
    fn protocol_rejects_unknown_fields_on_all_request_shapes() {
        for method in ["actions", "recommend", "observe", "apply"] {
            let mut request = json!({"id":"request", "method":method, "unexpected":true});
            if method != "apply" {
                request["player"] = json!(0);
            }
            if method == "apply" {
                request["command"] = json!({"type":"advance"});
            }
            assert!(
                serde_json::from_value::<Request>(request).is_err(),
                "{method}"
            );
        }
        assert!(
            serde_json::from_value::<Request>(
                json!({"id":"request","method":"actions","player":0})
            )
            .is_ok()
        );
    }
    #[test]
    fn clay_roof_cli_retains_explicit_renovation_cost_choice() {
        let choice = r#"{"reed":{"kind":"roofs","clay":1,"wood":0},"frame":null}"#;
        let cli = Cli::try_parse_from([
            "agricola",
            "farm",
            "--player",
            "0",
            "--plan",
            r#"{"type":"renovate","route":"direct_to_stone"}"#,
            "--renovation-cost",
            choice,
            "--id",
            "roof-renovation",
        ])
        .unwrap();
        let Action::Farm {
            renovation_cost: Some(parsed),
            ..
        } = cli.action
        else {
            panic!("missing renovation substitution");
        };
        assert_eq!(
            serde_json::from_str::<agricola_core::cards::HouseCostPlan>(&parsed).unwrap(),
            agricola_core::cards::HouseCostPlan {
                miser: false,
                cat_lover: None,
                spars: None,
                expert_builder: Default::default(),
                construction_discount: None,
                contractor_resource: None,
                designer: None,
                reed: agricola_core::cards::ReedCostPlan::Roofs { clay: 1, wood: 0 },
                frame: None
            }
        );
    }

    #[test]
    fn farm_cli_rejects_removed_renovation_reed_flag() {
        assert!(
            Cli::try_parse_from([
                "agricola",
                "farm",
                "--player",
                "0",
                "--plan",
                r#"{"type":"renovate","route":"next_material"}"#,
                "--renovation-reed",
                r#"{"card":"101036","amount":1}"#,
                "--id",
                "old-roof-choice",
            ])
            .is_err()
        );
    }
    #[test]
    fn perpetual_student_cli_accepts_only_the_random_request() {
        let cli = Cli::try_parse_from([
            "agricola",
            "choose-random-occupation",
            "--player",
            "0",
            "--id",
            "student",
        ])
        .unwrap();
        assert!(
            matches!(cli.action, Action::ChooseRandomOccupation { player: 0, ref id, .. } if id == "student")
        );
        assert!(
            Cli::try_parse_from([
                "agricola",
                "choose-random-occupation",
                "--player",
                "0",
                "--id",
                "student",
                "--card",
                "101172"
            ])
            .is_err()
        );
    }
}
