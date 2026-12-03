//! Physical identities used by the classic-edition engine. Metadata
//! does not imply that a card's rules are executable; that separate catalog
//! lives in `cards`.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deck {
    Alpha,
    Beta,
    Bi,
    Cz,
    Delta,
    E,
    Epsilon,
    Fl,
    Fr,
    I,
    G,
    Gamma,
    K,
    Nl,
    O,
    P,
    Wa,
    Z,
}
impl Deck {
    /// Original base-game decks used by the default setup.
    pub const BASE: [Self; 3] = [Self::E, Self::I, Self::K];
    /// Every deck in the engine's card identity catalog.
    pub const ALL_ACTIVE: [Self; 18] = [
        Self::Alpha,
        Self::Beta,
        Self::Bi,
        Self::Cz,
        Self::Delta,
        Self::E,
        Self::Epsilon,
        Self::Fl,
        Self::Fr,
        Self::G,
        Self::Gamma,
        Self::I,
        Self::K,
        Self::Nl,
        Self::O,
        Self::P,
        Self::Wa,
        Self::Z,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    MajorImprovement,
    MinorImprovement,
    Occupation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCardId;
impl fmt::Display for InvalidCardId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("expected a canonical active AG1 card ID")
    }
}
impl std::error::Error for InvalidCardId {}
impl TryFrom<u32> for CardId {
    type Error = InvalidCardId;
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        METADATA
            .binary_search_by_key(&value, |entry| entry.id.0)
            .map(|index| METADATA[index].id)
            .map_err(|_| InvalidCardId)
    }
}
impl FromStr for CardId {
    type Err = InvalidCardId;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_digit()) {
            return Err(InvalidCardId);
        }
        let id = Self::try_from(value.parse::<u32>().map_err(|_| InvalidCardId)?)?;
        if id.source_id() != value {
            return Err(InvalidCardId);
        }
        Ok(id)
    }
}
impl fmt::Display for CardId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.source_id())
    }
}
impl Serialize for CardId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.source_id())
    }
}
impl<'de> Deserialize<'de> for CardId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}
impl CardId {
    pub fn source_id(self) -> &'static str {
        metadata(self).source_id
    }
    pub const fn numeric(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CardMetadata {
    pub id: CardId,
    pub kind: CardKind,
    pub deck: Option<Deck>,
    pub min_players: Option<u8>,
    #[serde(skip)]
    source_id: &'static str,
    #[serde(skip)]
    bread_icon: bool,
    #[serde(skip)]
    pan_icon: bool,
}
pub fn metadata(id: CardId) -> &'static CardMetadata {
    &METADATA[METADATA
        .binary_search_by_key(&id.0, |entry| entry.id.0)
        .expect("CardId membership is validated at construction")]
}
pub fn all_metadata() -> &'static [CardMetadata] {
    &METADATA
}

/// Whether a card counts as a baking improvement, independent of whether
/// this engine already implements the card's effect.
pub fn has_bread_icon(id: CardId) -> bool {
    metadata(id).bread_icon
}

/// Whether a card counts as having a cooking-pot icon.
pub fn has_pan_icon(id: CardId) -> bool {
    metadata(id).pan_icon
}

pub(crate) fn has_bonus_point_icon(id: CardId) -> bool {
    BONUS_POINT_ICON_CARDS.binary_search(&id.numeric()).is_ok()
}

// Classic print icon flags, including the Gardening Enthusiast and Turkey Breeder corrections.
#[rustfmt::skip]
const BONUS_POINT_ICON_CARDS: &[u32] = &[
    101007, 101008, 101009, 101021, 101023, 101028, 101076, 101083,
    101089, 101094, 101098, 101100, 101110, 101122, 101123, 101133,
    101135, 101144, 101146, 101156, 101170, 101172, 101173, 101174,
    101177, 101189, 101197, 101217, 101221, 101227, 101236, 101246,
    101273, 101274, 101276, 101280, 101282, 101337, 101339, 103315,
    103317, 103319, 103320, 103321, 103323, 103330, 103333, 103335,
    105009, 105011, 105012, 105014, 105015, 105016, 105018, 105023,
    107009, 107015, 107017, 107018, 107023, 108002, 108003, 108007,
    108019, 108021, 108023, 108027, 108028, 108030, 108058, 108066,
    108067, 108070, 108081, 108088, 108098, 108109, 108111, 108114,
    110010, 110026, 110030, 110031, 110038, 110046, 110050, 110051,
    110052, 110053, 110060, 110063, 110065, 110068, 110071, 110072,
    110081, 110083, 110086, 110087, 110097, 110098, 110104, 110114,
    111018, 111020, 111034, 111035, 111050, 111065, 111066, 111075,
    111082, 111087, 111089, 111090, 111091, 111101, 111107, 111120,
    112004, 112013, 112016, 112023, 112024, 112039, 112047, 112059,
    112105, 112109, 112115, 112121, 112125, 112128, 112139, 112146,
    112150, 112152, 113002, 113009, 113013, 113018, 114005, 114006,
    114007, 114010, 114012, 114021, 114023, 115004, 115008, 115041,
    115043, 115052, 115058, 115059, 115064, 115067, 115073, 115082,
    115085, 115086, 115093,
];

include!("card_metadata_static.rs");

#[allow(non_upper_case_globals)]
impl CardId {
    pub const PeltRoof: Self = Self(108091);
    pub const OldestOccupation: Self = Self(108042);
    pub const Headmaster: Self = Self(108030);
    pub const FishSeller: Self = Self(108017);
    pub const AlternativeDesigner: Self = Self(108001);
    pub const EarlyRiser: Self = Self(108014);
    pub const GrainLover: Self = Self(108027);
    pub const FoodCritic: Self = Self(108019);
    pub const Astronomer: Self = Self(108007);
    pub const Freeloader: Self = Self(108020);
    pub const Vegetarian: Self = Self(108057);
    pub const Opportunist: Self = Self(108043);
    pub const LateSleeper: Self = Self(108037);
    pub const LateBloomer: Self = Self(108036);
    pub const MasterBakersApprentice: Self = Self(108038);
    pub const PondWatchman: Self = Self(108046);
    pub const Pilgrim: Self = Self(108045);
    pub const BeerMuseum: Self = Self(112005);
    pub const Mathematician: Self = Self(108039);
    pub const Hobbyist: Self = Self(108032);
    pub const Ringmaster: Self = Self(108048);
    pub const StoneTrader: Self = Self(108052);
    pub const Glutton: Self = Self(108023);
    pub const Almanac: Self = Self(108061);
    pub const Gimlet: Self = Self(108077);
    pub const StoneCrane: Self = Self(108112);
    pub const Chronicle: Self = Self(108068);
    pub const BarteringHut: Self = Self(108064);
    pub const BakingField: Self = Self(108063);
    pub const BountifulHarvest: Self = Self(108067);
    pub const HarvestFeast: Self = Self(108080);
    pub const FishFarm: Self = Self(108115);
    pub const PineForest: Self = Self(108092);
    pub const Hammer: Self = Self(108079);
    pub const Paddocks: Self = Self(108090);
    pub const PrivateSchool: Self = Self(108096);
    pub const BeehiveOven: Self = Self(108065);
    pub const MeatPie: Self = Self(108088);
    pub const PumpkinPie: Self = Self(108098);
    pub const Inventor: Self = Self(108034);
    pub const Artisan: Self = Self(108006);
    pub const GlassBlower: Self = Self(108022);
    pub const AnimalFarmer: Self = Self(108002);
    pub const Grump: Self = Self(108028);
    pub const Dunghill: Self = Self(108072);
    pub const HorseBarn: Self = Self(108084);
    pub const SeasonalPlants: Self = Self(108104);
    pub const BakersDaughter: Self = Self(108009);
    pub const CarrotCakeBaker: Self = Self(108011);
    pub const Helper: Self = Self(108031);
    pub const Understudy: Self = Self(108056);
    pub const CarrotFarmer: Self = Self(108012);
    pub const FishermansApprentice: Self = Self(108018);
    pub const Businesswoman: Self = Self(108025);
    pub const ExtraEffort: Self = Self(108074);
    pub const ItinerantLaborers: Self = Self(108086);
    pub const SeedMaster: Self = Self(108049);
    pub const VillageFarmer: Self = Self(108058);
    pub const Waltzer: Self = Self(105010);
    pub const FamilySingers: Self = Self(105009);
    pub const Neutrality: Self = Self(105016);
    pub const CompulsoryEducation: Self = Self(105019);
    pub const CoffeeHouse: Self = Self(105013);
    pub const Spielefest: Self = Self(105014);
    pub const SchnitzelMallet: Self = Self(105018);
    pub const Lederhosen: Self = Self(105023);
    pub const WellBuilder: Self = Self(101220);
    pub const ClayPlasterer: Self = Self(101241);
    pub const WritingDesk: Self = Self(101049);
    pub const Businessman: Self = Self(101228);
    pub const Merchant: Self = Self(101179);
    pub const MadonnaStatue: Self = Self(101038);
    pub const BrewingKiln: Self = Self(103315);
    pub const SausageGrinder: Self = Self(108102);
    pub const StoneCarversHall: Self = Self(108114);
    pub const PotteryMaker: Self = Self(111115);
    pub const WaterStudio: Self = Self(115048);
    pub const Singer: Self = Self(108050);
    pub const ClassicStoneCarrier: Self = Self(101210);
    pub const StoneCarrier: Self = Self(108051);
    pub const FarmersMarket: Self = Self(108075);
    pub const MagicBeans: Self = Self(108087);
    pub const ReedSale: Self = Self(108100);
    pub const Bard: Self = Self(108010);
    pub const ReedBeds: Self = Self(108099);
    pub const StoneKitchen: Self = Self(108113);
    pub const VegetableScoop: Self = Self(108117);
    pub const WoodenBridge: Self = Self(108119);
    pub const DiamondMine: Self = Self(110073);
    pub const FlowerPot: Self = Self(110082);
    pub const ApplePicker: Self = Self(110003);
    pub const BuriedTreasure: Self = Self(110067);
    pub const MountainCave: Self = Self(110095);
    pub const Steamer: Self = Self(110108);
    pub const LargeGreenhouse: Self = Self(111021);
    pub const Bookcase: Self = Self(111022);
    pub const HerringPot: Self = Self(111033);
    pub const Underbrush: Self = Self(111038);
    pub const PulleyWell: Self = Self(111042);
    pub const DutchMountain: Self = Self(111045);
    pub const Barge: Self = Self(111054);
    pub const Excavator: Self = Self(111063);
    pub const CloisterRuins: Self = Self(112018);
    pub const Game: Self = Self(115057);
    pub const SunFarmer: Self = Self(115111);
    pub const Diary: Self = Self(115017);
    pub const TripToTheLake: Self = Self(115053);
    pub const VegetableHarvest: Self = Self(115055);
    pub const GrainSpeculator: Self = Self(115084);
    pub const FamilyCounselor: Self = Self(108015);
    pub const Amazon: Self = Self(110001);
    pub const Stage: Self = Self(111007);
    pub const Brook: Self = Self(111012);
    pub const HobbyMathematician: Self = Self(112041);
    pub const FounderOfTheOrder: Self = Self(112048);
    pub const Priest: Self = Self(112050);
    pub const Recluse: Self = Self(112155);
    pub const Necklace: Self = Self(115037);
    pub const AnimalWelfarist: Self = Self(115062);
    pub const CattleDealer: Self = Self(115070);
    pub const ChildCareWorker: Self = Self(115071);
    pub const CowboyAndMother: Self = Self(115075);
    pub const DebtCollector: Self = Self(115076);
    pub const DoveHunter: Self = Self(115077);
    pub const DrawingGenius: Self = Self(115078);
    pub const DrinkerOfAbsinthe: Self = Self(115079);
    pub const Fiddler: Self = Self(115081);
    pub const GardeningEnthusiast: Self = Self(115082);
    pub const GoodFriend: Self = Self(115083);
    pub const Harvester: Self = Self(115085);
    pub const HeadOfTheRevolution: Self = Self(115086);
    pub const ImmigrantsSon: Self = Self(115087);
    pub const Journeyman: Self = Self(115088);
    pub const LandscapeGardener: Self = Self(115089);
    pub const LemonTrader: Self = Self(115090);
    pub const ManualLabourer: Self = Self(115091);
    pub const MartialArtist: Self = Self(115092);
    pub const Mastermind: Self = Self(115093);
    pub const Oceanographer: Self = Self(115096);
    pub const ParquetSetter: Self = Self(115097);
    pub const PasteurizationExpert: Self = Self(115098);
    pub const PearPeeler: Self = Self(115099);
    pub const Prefect: Self = Self(115102);
    pub const Prosecutor: Self = Self(115103);
    pub const SailboatConstructor: Self = Self(115106);
    pub const SculptorsSon: Self = Self(115107);
    pub const StageStar: Self = Self(115109);
    pub const Stroller: Self = Self(115110);
    pub const WealthiestEuropean: Self = Self(115117);
    pub const WoodGatherers: Self = Self(115118);
    pub const Workaholic: Self = Self(115119);
    pub const WritingManiac: Self = Self(115120);
    pub const Fireplace2: Self = Self(101001);
    pub const Fireplace3: Self = Self(101002);
    pub const CookingHearth4: Self = Self(101003);
    pub const CookingHearth5: Self = Self(101004);
    pub const ClayOven: Self = Self(101005);
    pub const StoneOven: Self = Self(101006);
    pub const Joinery: Self = Self(101007);
    pub const Pottery: Self = Self(101008);
    pub const BasketmakersWorkshop: Self = Self(101009);
    pub const Well: Self = Self(101010);
    pub const FishingRod: Self = Self(101012);
    pub const HalfTimberedHouse: Self = Self(101021);
    pub const Manger: Self = Self(101023);
    pub const Clogs: Self = Self(101028);
    pub const BakersOven: Self = Self(101014);
    pub const Raft: Self = Self(101022);
    pub const GypsyCrock: Self = Self(101019);
    pub const Spices: Self = Self(101025);
    pub const MarketStall: Self = Self(101039);
    pub const BuildingMaterial: Self = Self(101016);
    pub const HelpfulNeighbors: Self = Self(101042);
    pub const SimpleFireplace: Self = Self(101020);
    pub const WoodFiredOven: Self = Self(101027);
    pub const BakersKitchen: Self = Self(101065);
    pub const VillageWell: Self = Self(101066);
    pub const StrawberryPatch: Self = Self(101069);
    pub const Bakehouse: Self = Self(101106);
    pub const WeeklyMarket: Self = Self(101104);
    pub const Lumber: Self = Self(101107);
    pub const Bookshelf: Self = Self(101112);
    pub const MinorCookingHearth: Self = Self(101128);
    pub const CornSheaf: Self = Self(101129);
    pub const HerbGarden: Self = Self(101130);
    pub const BreadPaddle: Self = Self(101111);
    pub const Mendicant: Self = Self(101153);
    pub const MasterBaker: Self = Self(101149);
    pub const Baker: Self = Self(101150);
    pub const BreadSeller: Self = Self(101155);
    pub const CharcoalBurner: Self = Self(101182);
    pub const Patron: Self = Self(101192);
    pub const LandingNet: Self = Self(101126);
    pub const Canoe: Self = Self(101030);
    pub const CarpPond: Self = Self(101031);
    pub const ReedPond: Self = Self(101048);
    pub const WoodCart: Self = Self(101079);
    pub const GrainCart: Self = Self(101074);
    pub const FeedPellets: Self = Self(101338);
    pub const HandMill: Self = Self(101075);
    pub const Woodcutter: Self = Self(101176);
    pub const ClayDeliveryman: Self = Self(101187);
    pub const ClayMixer: Self = Self(101188);
    pub const ReedCollector: Self = Self(101205);
    pub const WoodCollector: Self = Self(101235);
    pub const AnimalPen: Self = Self(101024);
    pub const ShepherdsPipe: Self = Self(101029);
    pub const Shepherd: Self = Self(101203);
    pub const CornScoop: Self = Self(101035);
    pub const FruitTree: Self = Self(101043);
    pub const PrivateForest: Self = Self(101045);
    pub const SackCart: Self = Self(101046);
    pub const Quarry: Self = Self(101054);
    pub const StoneTongs: Self = Self(101056);
    pub const Dovecote: Self = Self(101057);
    pub const CattleMarket: Self = Self(101060);
    pub const GoosePond: Self = Self(101072);
    pub const ChickenCoop: Self = Self(101084);
    pub const CookingCorner: Self = Self(101085);
    pub const Flagon: Self = Self(101087);
    pub const SeedSeller: Self = Self(101296);
    pub const DuckPond: Self = Self(101114);
    pub const Beehive: Self = Self(101108);
    pub const Granary: Self = Self(101116);
    pub const Sawmill: Self = Self(101122);
    pub const SwanLake: Self = Self(101140);
    pub const BoarBreeding: Self = Self(101141);
    pub const StoneCart: Self = Self(101142);
    pub const StoneExchange: Self = Self(101143);
    pub const LandAgent: Self = Self(101147);
    pub const MasterBrewer: Self = Self(101154);
    pub const Undergardener: Self = Self(101166);
    pub const Conjurer: Self = Self(101167);
    pub const StreetMusician: Self = Self(101257);
    pub const SeasonalWorker: Self = Self(101202);
    pub const Greengrocer: Self = Self(101168);
    pub const CattleWhisperer: Self = Self(101201);
    pub const MasterShepherd: Self = Self(101204);
    pub const Swineherd: Self = Self(101206);
    pub const Stableman: Self = Self(101207);
    pub const Stockman: Self = Self(101213);
    pub const FieldWorker: Self = Self(101224);
    pub const CornProfiteer: Self = Self(101239);
    pub const Sycophant: Self = Self(101229);
    pub const SocialClimber: Self = Self(101222);
    pub const FarmSteward: Self = Self(101233);
    pub const AdoptiveParents: Self = Self(101267);
    pub const Lover: Self = Self(101291);
    pub const Midwife: Self = Self(101232);
    pub const Cowherd: Self = Self(101240);
    pub const MarketCrier: Self = Self(101245);
    pub const SheepWhisperer: Self = Self(101250);
    pub const Outrider: Self = Self(101261);
    pub const FencePlacer: Self = Self(101263);
    pub const FenceDeliveryman: Self = Self(101265);
    pub const FenceBuilder: Self = Self(101264);
    pub const Slaughterman: Self = Self(101299);
    pub const PigWhisperer: Self = Self(101302);
    pub const SchnapsDistiller: Self = Self(101300);
    pub const Windmill: Self = Self(101017);
    pub const FishTrap: Self = Self(101095);
    pub const ReedExchange: Self = Self(101096);
    pub const Slaughterhouse: Self = Self(101097);
    pub const ClayPit: Self = Self(101131);
    pub const BerryPicker: Self = Self(101152);
    pub const Turner: Self = Self(101158);
    pub const MeatSeller: Self = Self(101162);
    pub const DockWorker: Self = Self(101171);
    pub const Basketmaker: Self = Self(101183);
    pub const ClayFirer: Self = Self(101185);
    pub const ClaySeller: Self = Self(101186);
    pub const Quarryman: Self = Self(101209);
    pub const Potter: Self = Self(101214);
    pub const Butcher: Self = Self(101247);
    pub const StoneCarver: Self = Self(101256);
    pub const Cabinetmaker: Self = Self(101258);
    pub const WoodDeliveryman: Self = Self(101283);
    pub const WoodDistributor: Self = Self(101284);
    pub const Tinsmith: Self = Self(101285);
    pub const StorehouseClerk: Self = Self(101287);
    pub const StorehouseKeeper: Self = Self(101288);
    pub const Weaver: Self = Self(101309);
    pub const Guildmaster: Self = Self(101341);
    pub const ClayWorker: Self = Self(101290);
    pub const Millstone: Self = Self(101041);
    pub const Rake: Self = Self(101076);
    pub const WoodenPath: Self = Self(101083);
    pub const ClayPath: Self = Self(101089);
    pub const PavedRoad: Self = Self(101094);
    pub const WoodenStrongbox: Self = Self(101123);
    pub const Horse: Self = Self(101135);
    pub const Mansion: Self = Self(101144);
    pub const Farmer: Self = Self(101160);
    pub const Fisherman: Self = Self(101161);
    pub const Ratcatcher: Self = Self(101198);
    pub const HeadOfTheFamily: Self = Self(101159);
    pub const FieldWarden: Self = Self(101163);
    pub const ClayDigger: Self = Self(101230);
    pub const Juggler: Self = Self(101237);
    pub const MasterForester: Self = Self(101164);
    pub const Pastor: Self = Self(101193);
    pub const Grocer: Self = Self(101184);
    pub const YeomanFarmer: Self = Self(101165);
    pub const EstateManager: Self = Self(101170);
    pub const Tutor: Self = Self(101174);
    pub const WoodenHutBuilder: Self = Self(101177);
    pub const LordOfTheManor: Self = Self(101189);
    pub const Braggart: Self = Self(101197);
    pub const OrganicFarmer: Self = Self(101274);
    pub const SchnapsDistillery: Self = Self(101098);
    pub const Brewery: Self = Self(101110);
    pub const ResourceSeller: Self = Self(101310);
    pub const Pieceworker: Self = Self(101268);
    pub const Academic: Self = Self(101148);
    pub const Cook: Self = Self(101181);
    pub const BakingTray: Self = Self(101015);
    pub const Ceramics: Self = Self(101033);
    pub const Axe: Self = Self(101013);
    pub const Carpenter: Self = Self(101218);
    pub const ClaySupports: Self = Self(101037);
    pub const ClayRoof: Self = Self(101036);
    pub const StoneBreaker: Self = Self(101303);
    pub const BuildersTrowel: Self = Self(101050);
    pub const Conservator: Self = Self(101200);
    pub const Renovator: Self = Self(101199);
    pub const Stonecutter: Self = Self(101211);
    pub const Thatcher: Self = Self(101157);
    pub const Ladder: Self = Self(101091);
    pub const StrawThatchedRoof: Self = Self(101099);
    pub const Bricklayer: Self = Self(101243);
    pub const Taster: Self = Self(101260);
    pub const Magician: Self = Self(101311);
    pub const Yoke: Self = Self(101124);
    pub const Broom: Self = Self(101125);
    pub const Smallholder: Self = Self(101286);
    pub const OxTeam: Self = Self(101134);
    pub const Lasso: Self = Self(101088);
    pub const Guest: Self = Self(101073);
    pub const ReedHut: Self = Self(101138);
    pub const HolidayHouse: Self = Self(101071);
    pub const CornStorehouse: Self = Self(101086);
    pub const Layabout: Self = Self(101244);
    pub const WaterMill: Self = Self(101103);
    pub const Outhouse: Self = Self(101044);
    pub const Chief: Self = Self(101172);
    pub const ChiefDaughter: Self = Self(101173);
    pub const Reeve: Self = Self(101217);
    pub const VillageElder: Self = Self(101221);
    pub const Constable: Self = Self(101276);
    pub const HouseSteward: Self = Self(101282);
    pub const MilkingStool: Self = Self(101133);
    pub const Loom: Self = Self(101146);
    pub const MilkingHand: Self = Self(101246);
    pub const Greenhouse: Self = Self(101117);
    pub const Maid: Self = Self(101190);
    pub const Manservant: Self = Self(101231);
    pub const ClayHutBuilder: Self = Self(101242);
    pub const WaterCarrier: Self = Self(101262);
    pub const ShepherdBoy: Self = Self(101298);
    pub const AnimalHandler: Self = Self(101305);
    pub const Foreman: Self = Self(101308);
    pub const Plane: Self = Self(101026);
    pub const WoodenCrane: Self = Self(101082);
    pub const AnimalDealer: Self = Self(101259);
    pub const SheepFarmer: Self = Self(101297);
    pub const HutBuilder: Self = Self(101178);
    pub const PloughDriver: Self = Self(101194);
    pub const FieldWatchman: Self = Self(101225);
    pub const Groom: Self = Self(101254);
    pub const Scholar: Self = Self(101279);
    pub const Ploughman: Self = Self(101293);
    pub const TruffleDigger: Self = Self(108055);
    pub const OverseersSon: Self = Self(110028);
    pub const Barracks: Self = Self(111060);
    pub const WoodCutter: Self = Self(111105);
    pub const Winterer: Self = Self(111117);
    pub const Porter: Self = Self(112043);
    pub const Engraver: Self = Self(112133);
    pub const ArtDirector: Self = Self(115063);
    pub const Powerbroker: Self = Self(115101);
    pub const Alms: Self = Self(101064);
    pub const Hayrick: Self = Self(115016);
    pub const Haystack: Self = Self(115030);
    pub const StarMeal: Self = Self(115044);
    pub const ButterChurn: Self = Self(101053);
    pub const GrainFarmer: Self = Self(108026);
    pub const PancakePan: Self = Self(111044);
    pub const SmallFarmer: Self = Self(112040);
    pub const LandscapePainter: Self = Self(112042);
    pub const Freemason: Self = Self(112135);
    pub const PicnicOnGrass: Self = Self(115010);
    pub const PipeSmoker: Self = Self(115100);
    pub const Digger: Self = Self(115108);
    pub const Spindle: Self = Self(101051);
    pub const Harbormaster: Self = Self(108029);
    pub const Trickster: Self = Self(108059);
    pub const LampOil: Self = Self(110094);
    pub const MilkJug: Self = Self(111019);
    pub const Ditch: Self = Self(111014);
    pub const BeachChair: Self = Self(111020);
    pub const NlCornSheaf: Self = Self(111027);
    pub const DistantPrincess: Self = Self(111087);
    pub const ClothMerchant: Self = Self(111088);
    pub const General: Self = Self(111089);
    pub const WomanWeighingPearls: Self = Self(111090);
    pub const Harlequin: Self = Self(111091);
    pub const WashWoman: Self = Self(111096);
    pub const WoodGleaner: Self = Self(111110);
    pub const Ministry: Self = Self(112118);
    pub const VillageDruid: Self = Self(115116);
    pub const Magnate: Self = Self(105011);
    pub const FarmersBall: Self = Self(105015);
    pub const Environmentalist: Self = Self(105008);
    pub const UnusualArchitecture: Self = Self(105022);
    pub const AnimalHolder: Self = Self(108003);
    pub const Hermit: Self = Self(108021);
    pub const TileMaker: Self = Self(110052);
    pub const Apprentice: Self = Self(108004);
    pub const Architect: Self = Self(108005);
    pub const Brewer: Self = Self(111065);
    pub const OysterEater: Self = Self(111066);
    pub const Schoolmaster: Self = Self(111067);
    pub const Autodidact: Self = Self(111068);
    pub const MinkBreeder: Self = Self(111069);
    pub const LeftWinger: Self = Self(111070);
    pub const Maidservant: Self = Self(111071);
    pub const SalvationArmyOfficer: Self = Self(111072);
    pub const Companion: Self = Self(111073);
    pub const FieldMessenger: Self = Self(111074);
    pub const KitchenMaid: Self = Self(111077);
    pub const Plumber: Self = Self(111078);
    pub const FarmersDaughter: Self = Self(111079);
    pub const WitchOfHaarlem: Self = Self(111080);
    pub const FreedomFighter: Self = Self(111081);
    pub const Knight: Self = Self(111082);
    pub const BasketmakersSon: Self = Self(111083);
    pub const GrandPensionary: Self = Self(111084);
    pub const Gauger: Self = Self(111085);
    pub const Investor: Self = Self(111086);
    pub const WellInspector: Self = Self(112031);
    pub const ArdennesForest: Self = Self(112002);
    pub const AmusementPark: Self = Self(115003);
    pub const Orchard: Self = Self(115038);
    pub const PlumPatch: Self = Self(110100);
    pub const UndisturbedPond: Self = Self(110111);
    pub const Engineer: Self = Self(110017);
    pub const DutchWindmill: Self = Self(111001);
    pub const ClutchDrive: Self = Self(112001);
    pub const BeggingLetter: Self = Self(112003);
    pub const BeerTable: Self = Self(112004);
    pub const BeerParlor: Self = Self(112006);
    pub const ComicShop: Self = Self(112007);
    pub const SteamEngine: Self = Self(112008);
    pub const BowlerHat: Self = Self(112009);
    pub const FrankiPile: Self = Self(112010);
    pub const IslandsOfPeace: Self = Self(112011);
    pub const CastIronOven: Self = Self(112012);
    pub const IdealLandscape: Self = Self(112013);
    pub const CatTongue: Self = Self(112014);
    pub const NoSonOfMan: Self = Self(112015);
    pub const NoPotato: Self = Self(112016);
    pub const GreyMatter: Self = Self(112017);
    pub const LaGraceFountain: Self = Self(112019);
    pub const MarketFountain: Self = Self(112020);
    pub const MarlyMachine: Self = Self(112021);
    pub const MaterneJam: Self = Self(112022);
    pub const PilgrimageSite: Self = Self(112023);
    pub const CarrotMuseum: Self = Self(112123);
    pub const ServingMaid: Self = Self(114019);
    pub const ClearCutting: Self = Self(108069);
    pub const DebrisDealer: Self = Self(110015);
    pub const HillFarmer: Self = Self(110029);
    pub const JunkRoom: Self = Self(111009);
    pub const Doula: Self = Self(112036);
    pub const OldMaster: Self = Self(112131);
    pub const Grafter: Self = Self(108024);
    pub const GovernorGeneral: Self = Self(111075);
    pub const CheeseCarrier: Self = Self(111076);
    pub const MilkingShed: Self = Self(101093);
    pub const Rancher: Self = Self(101340);
    pub const BigBangTheorist: Self = Self(112058);
    pub const PloughmansAssistant: Self = Self(111111);
    pub const HighClassCourtesan: Self = Self(115072);
    pub const Pulley: Self = Self(108097);
    pub const MigrantWorkers: Self = Self(108089);
    pub const SeedSpreader: Self = Self(108105);
    pub const Shovel: Self = Self(108110);
    pub const RacingStableManager: Self = Self(115104);
    pub const Trailblazer: Self = Self(115113);
    pub const ThreshingBoard: Self = Self(101067);
    pub const Flail: Self = Self(101113);
    pub const PloughMaker: Self = Self(101195);
    pub const HoeMaker: Self = Self(108033);
    pub const GardeningTools: Self = Self(108076);
    pub const FenceHelper: Self = Self(108016);
    pub const Therapist: Self = Self(105003);
    pub const BuildingTycoon: Self = Self(105007);
    pub const PlentifulFields: Self = Self(108093);
    pub const Puppeteer: Self = Self(101249);
    pub const WoodCarver: Self = Self(101301);
    pub const FenceOverseer: Self = Self(101312);
    pub const Cooper: Self = Self(103328);
    pub const Portrait: Self = Self(103317);
    pub const Ranch: Self = Self(103321);
    pub const GameDesigner: Self = Self(103333);
    pub const CubeCutter: Self = Self(103335);
    pub const Wintercrafter: Self = Self(108060);
    pub const Botanist: Self = Self(112148);
    pub const Serf: Self = Self(101266);
    pub const ErrantOven: Self = Self(108073);
    pub const Lutenist: Self = Self(112044);
    pub const PotatoHarvester: Self = Self(111118);
    pub const Hayloft: Self = Self(108081);
    pub const DrainedPond: Self = Self(110076);
    pub const PrizeWinningSheep: Self = Self(110101);
    pub const GrainHarvester: Self = Self(111112);
    pub const ParForceHunting: Self = Self(115039);
    pub const Field: Self = Self(101011);
    pub const Stable: Self = Self(101052);
    pub const StoneHouseExtension: Self = Self(101055);
    pub const WoodenHutExtension: Self = Self(101081);
    pub const ClayHutExtension: Self = Self(101132);
    pub const Tavern: Self = Self(101100);
    pub const ChurchWarden: Self = Self(101227);
    pub const ClayDeposit: Self = Self(101337);
    pub const Basket: Self = Self(101034);
    pub const MushroomCollector: Self = Self(101196);
    pub const Storyteller: Self = Self(101169);
    pub const Manure: Self = Self(101092);
    pub const Gardener: Self = Self(101226);
    pub const HarvestHelper: Self = Self(101223);
    pub const Vineyard: Self = Self(105021);
    pub const Copse: Self = Self(101078);
    pub const Spinney: Self = Self(101080);
    pub const Beanfield: Self = Self(101018);
    pub const LettucePatch: Self = Self(101047);
    pub const Fieldsman: Self = Self(101219);
    pub const PlanterBox: Self = Self(101090);
    pub const PotatoDibber: Self = Self(101032);
    pub const Dancer: Self = Self(101212);
    pub const AnimalKeeper: Self = Self(101216);
    pub const Stablemaster: Self = Self(101208);
    pub const CattleBreeder: Self = Self(101295);
    pub const PigBreeder: Self = Self(101252);
    pub const ShepherdsCrook: Self = Self(101077);
    pub const PigCatcher: Self = Self(101253);
    pub const WildlifeReserve: Self = Self(101102);
    pub const AnimalFeed: Self = Self(101101);
    pub const AnimalYard: Self = Self(101058);
    pub const DrinkingTrough: Self = Self(101059);
    pub const Bust: Self = Self(103316);
    pub const MiniPasture: Self = Self(101040);
    pub const Sawhorse: Self = Self(101121);
    pub const HedgeKeeper: Self = Self(101175);
    pub const RidingPlough: Self = Self(101061);
    pub const MoldboardPlough: Self = Self(101063);
    pub const Harrow: Self = Self(101068);
    pub const Punner: Self = Self(101070);
    pub const TurnwrestPlow: Self = Self(101062);
    pub const Forester: Self = Self(101278);
    pub const LiquidManure: Self = Self(101118);
    pub const Acreage: Self = Self(101105);
    pub const TurnipField: Self = Self(101137);
    pub const SwingPlough: Self = Self(101115);
    pub const CrookedPlough: Self = Self(101119);
    pub const TenantFarmer: Self = Self(101215);
    pub const BrushMaker: Self = Self(101156);
    pub const MasterBuilder: Self = Self(101151);
    pub const HideFarmer: Self = Self(101236);
    pub const HobbyFarmer: Self = Self(101180);
    pub const Mason: Self = Self(101191);
    pub const NetFisherman: Self = Self(101248);

    pub const WoodBuyer: Self = Self(101234);
    pub const ReedBuyer: Self = Self(101251);
    pub const StoneBuyer: Self = Self(101255);

    pub const Chamberlain: Self = Self(101238);
    pub const HouseGoat: Self = Self(101120);
    pub const ForestPasture: Self = Self(101145);
    pub const AnimalTamer: Self = Self(101306);
    pub const SleepingCorner: Self = Self(101139);
    pub const Tanner: Self = Self(101280);
    pub const BasinMaker: Self = Self(101273);
    pub const Pelts: Self = Self(101339);
    pub const SpitRoast: Self = Self(101109);
    pub const Clapper: Self = Self(101127);
    pub const PerpetualStudent: Self = Self(101275);
    pub const WetNurse: Self = Self(101270);
    pub const AnimalBreeder: Self = Self(101307);
    pub const MarketWoman: Self = Self(101292);
    pub const AnimalTrainer: Self = Self(101342);
    pub const Manufacturer: Self = Self(101277);
    pub const Veterinarian: Self = Self(101304);
    pub const BrushwoodRoof: Self = Self(101136);
    pub const BrushwoodCollector: Self = Self(101294);
    pub const FrameBuilder: Self = Self(101272);
    pub const Educator: Self = Self(101271);
    pub const TravelingSalesman: Self = Self(101281);
    pub const BigBacker: Self = Self(105001);
    pub const ActionArtist: Self = Self(105002);
    pub const Acrobat: Self = Self(101269);
    pub const Countryman: Self = Self(101289);
    pub const Keg: Self = Self(103314);
    pub const Gentleman: Self = Self(103326);
    pub const VillageBeauty: Self = Self(103325);
    pub const Maypole: Self = Self(103320);
    pub const DozingBull: Self = Self(103322);
    pub const Barbecue: Self = Self(103318);
    pub const StumpJumpPlow: Self = Self(103313);
    pub const Taxidermist: Self = Self(103330);
    pub const PumpkinOil: Self = Self(103319);
    pub const SeedTrader: Self = Self(103332);
    pub const MotherOfTwins: Self = Self(103336);
    pub const GiantPumpkin: Self = Self(103323);
    pub const Scarecrow: Self = Self(103324);
    pub const Herald: Self = Self(103327);
    pub const Sower: Self = Self(103331);
    pub const DanceInstructor: Self = Self(103334);
    pub const MailCoachDriver: Self = Self(103329);
    pub const LovableVagabond: Self = Self(105005);
    pub const ChildProdigy: Self = Self(105012);
    pub const OpinionLeader: Self = Self(105006);
    pub const SkiInstructor: Self = Self(105004);
    pub const StyrianOak: Self = Self(105024);
    pub const EmergencyHousing: Self = Self(105020);
    pub const GuestWorker: Self = Self(105017);

    pub const OnlyChild: Self = Self(107009);
    pub const BeerFestival: Self = Self(107015);
    pub const WagonFort: Self = Self(107016);
    pub const HopsField: Self = Self(107018);
    pub const GoldenHands: Self = Self(107013);
    pub const TeacherOfNations: Self = Self(107004);
    pub const WineCellar: Self = Self(107019);
    pub const Snitch: Self = Self(107010);
    pub const Seeress: Self = Self(107006);
    pub const Schoolhouse: Self = Self(107014);
    pub const FiveYearPlan: Self = Self(107024);
    pub const Robber: Self = Self(107011);
    pub const JackOfAllTrades: Self = Self(107003);
    pub const Governor: Self = Self(107001);
    pub const WeekendWorker: Self = Self(107002);
    pub const Bagpiper: Self = Self(107008);
    pub const Nicholas: Self = Self(107012);
    pub const Chapel: Self = Self(107017);
    pub const Bureaucrat: Self = Self(107007);
    pub const Hero: Self = Self(107005);
    pub const Golem: Self = Self(107020);
    pub const VenusFigure: Self = Self(107021);
    pub const Bible: Self = Self(107022);
    pub const HungerWall: Self = Self(107023);
    pub const TreeHouse: Self = Self(108116);
    pub const HolidayPresent: Self = Self(108083);
    pub const AnimalFarm: Self = Self(108062);
    pub const HiredHelpers: Self = Self(108082);
    pub const PearlSeeker: Self = Self(108044);
    pub const ResourceCollector: Self = Self(108047);
    pub const Birthstone: Self = Self(108066);
    pub const GrainMarket: Self = Self(108078);
    pub const PottersWheel: Self = Self(108094);
    pub const PrivateMarket: Self = Self(108095);
    pub const SheepMarket: Self = Self(108107);
    pub const SheepskinRug: Self = Self(108109);
    pub const Sickle: Self = Self(108111);
    pub const Auctioneer: Self = Self(108008);
    pub const ClayStarter: Self = Self(108013);
    pub const Corral: Self = Self(108070);
    pub const CowBell: Self = Self(108071);
    pub const Sheepdog: Self = Self(108108);
    pub const Stonepiler: Self = Self(108053);
    pub const TaxCollector: Self = Self(108054);
    pub const JobSeeker: Self = Self(108035);
    pub const Miner: Self = Self(108040);
    pub const Remodeling: Self = Self(108101);
    pub const WinterGarden: Self = Self(108118);
    pub const Scythe: Self = Self(108103);
    pub const IrrigationCanal: Self = Self(108085);
    pub const Mooch: Self = Self(108041);
    pub const SharedWall: Self = Self(108106);
    pub const Keys: Self = Self(110092);
    pub const CloisterDweller: Self = Self(110010);
    pub const OpenGate: Self = Self(110097);
    pub const Ruins: Self = Self(110106);
    pub const Godfather: Self = Self(110025);
    pub const FoodConnoisseur: Self = Self(110022);
    pub const HedgeMaster: Self = Self(110026);
    pub const Contractor: Self = Self(110011);
    pub const EdibleRoots: Self = Self(110077);
    pub const VillageFool: Self = Self(110053);
    pub const SundayWorker: Self = Self(110048);
    pub const Borrower: Self = Self(110006);
    pub const Hoarder: Self = Self(110030);
    pub const Attic: Self = Self(110060);
    pub const Cookies: Self = Self(110071);
    pub const SteelPlow: Self = Self(110109);
    pub const PettingZoo: Self = Self(110098);
    pub const HumbleFarmboy: Self = Self(110031);
    pub const ChangingPlans: Self = Self(110069);
    pub const Apprenticeship: Self = Self(110059);
    pub const LadyInWaiting: Self = Self(110033);
    pub const Heiress: Self = Self(110027);
    pub const BeeKeeper: Self = Self(110005);
    pub const OakCask: Self = Self(110096);
    pub const GrainSilo: Self = Self(110088);
    pub const BreadCarrier: Self = Self(110008);
    pub const Cowboy: Self = Self(110013);
    pub const AnimalBuyer: Self = Self(110002);
    pub const WineCloset: Self = Self(110114);
    pub const WheelbarrowPusher: Self = Self(110054);
    pub const Ram: Self = Self(110102);
    pub const CashCrop: Self = Self(110068);
    pub const Mailman: Self = Self(110035);
    pub const Politician: Self = Self(110041);
    pub const FenceDealer: Self = Self(110021);
    pub const VillageSchool: Self = Self(110112);
    pub const Kindling: Self = Self(110093);
    pub const GlassblowersShop: Self = Self(110086);
    pub const SiloGirl: Self = Self(110044);
    pub const BargainingBaker: Self = Self(110004);
    pub const IronPlow: Self = Self(110091);
    pub const FestivalHall: Self = Self(110079);
    pub const GemHunter: Self = Self(110024);
    pub const HomeGarden: Self = Self(110089);
    pub const Honeymoon: Self = Self(110090);
    pub const GoldMedal: Self = Self(110087);
    pub const Raspberries: Self = Self(110103);
    pub const Chef: Self = Self(110036);
    pub const TavernKeeper: Self = Self(110051);
    pub const WildBreeding: Self = Self(110113);
    pub const FishHook: Self = Self(110080);
    pub const StorehouseMinder: Self = Self(110047);
    pub const LivestockKeeper: Self = Self(110034);
    pub const ReedNursery: Self = Self(110104);
    pub const StableDeliveryman: Self = Self(110045);
    pub const BackDoor: Self = Self(110061);
    pub const Remodeler: Self = Self(110042);
    pub const Chemist: Self = Self(110009);
    pub const CovetousFarmer: Self = Self(110012);
    pub const CropRotator: Self = Self(110014);
    pub const Diplomat: Self = Self(110016);
    pub const MasterStableman: Self = Self(110037);
    pub const Minimalist: Self = Self(110038);
    pub const Pawnbroker: Self = Self(110039);
    pub const BoundaryStones: Self = Self(110065);
    pub const Birdcage: Self = Self(110063);
    pub const WoodWorker: Self = Self(110055);
    pub const SunriseAdmirer: Self = Self(110049);
    pub const BackyardWell: Self = Self(110062);
    pub const Bonfire: Self = Self(110064);
    pub const ResourceLender: Self = Self(110043);
    pub const Brazier: Self = Self(110066);
    pub const ClockworkMan: Self = Self(110070);
    pub const Fruitcake: Self = Self(110085);
    pub const FriendlyPastures: Self = Self(110084);
    pub const RotherhamPlow: Self = Self(110105);
    pub const PigWallow: Self = Self(110099);
    pub const FishPond: Self = Self(110081);
    pub const Studio: Self = Self(111005);
    pub const Caravan: Self = Self(111016);
    pub const FrontGarden: Self = Self(111018);
    pub const GardenWood: Self = Self(111026);
    pub const VegetableGarden: Self = Self(111031);
    pub const LoveLetter: Self = Self(111010);
    pub const CheeseMarket: Self = Self(111004);
    pub const DwellingMound: Self = Self(111029);
    pub const ParkBench: Self = Self(111024);
    pub const GrasshopperBundles: Self = Self(111013);
    pub const Parlor: Self = Self(111002);
    pub const YearOfDisaster: Self = Self(111003);
    pub const WaterHouse: Self = Self(111008);
    pub const DutchClaypipe: Self = Self(111030);
    pub const Spittoon: Self = Self(111011);
    pub const MinimumWage: Self = Self(111025);
    pub const RowBoat: Self = Self(111015);
    pub const WoodenShoes: Self = Self(111032);
    pub const StoneBank: Self = Self(111023);
    pub const LumberMill: Self = Self(111049);
    pub const WoodenGable: Self = Self(111035);
    pub const Bottles: Self = Self(111043);
    pub const Canal: Self = Self(111041);
    pub const Employer: Self = Self(111061);
    pub const EarlyGrain: Self = Self(111047);
    pub const Stockpile: Self = Self(111039);
    pub const Poorhouse: Self = Self(111046);
    pub const EastIndiaCompany: Self = Self(111052);
    pub const BeanBasket: Self = Self(111059);
    pub const ConArtist: Self = Self(111062);
    pub const ImpossibleCrate: Self = Self(111056);
    pub const SingleSidedPlow: Self = Self(111036);
    pub const GoldenEarring: Self = Self(111034);
    pub const OxCart: Self = Self(111040);
    pub const TulipField: Self = Self(111048);
    pub const CarriageTrip: Self = Self(111051);
    pub const NightWatch: Self = Self(111050);
    pub const HouseBoat: Self = Self(111053);
    pub const MonasticVows: Self = Self(111017);
    pub const Lawyer: Self = Self(111093);
    pub const Navvy: Self = Self(111095);
    pub const CheeseSeller: Self = Self(111097);
    pub const GrainReaper: Self = Self(111104);
    pub const Rationalist: Self = Self(111108);
    pub const ProlificWriter: Self = Self(111099);
    pub const LoveMessenger: Self = Self(111106);
    pub const Thresher: Self = Self(111109);
    pub const CanalBoatman: Self = Self(111114);
    pub const Collector: Self = Self(111119);
    pub const Suffragette: Self = Self(111113);
    pub const FlyingHousewife: Self = Self(111092);
    pub const IceSkateSharpener: Self = Self(111098);
    pub const GlassesMaker: Self = Self(111100);
    pub const HomoLudens: Self = Self(111094);
    pub const Discoverer: Self = Self(111101);
    pub const Matchmaker: Self = Self(111107);
    pub const ChoirBoy: Self = Self(111120);
    pub const PotatoEater: Self = Self(111116);
    pub const DancerAndSpy: Self = Self(111103);
    pub const CrownPrince: Self = Self(111102);
    pub const CutWillows: Self = Self(111028);
    pub const SheepHerder: Self = Self(111064);
    pub const Cypress: Self = Self(111058);
    pub const Backyard: Self = Self(111006);
    pub const JoyHouse: Self = Self(111057);
    pub const PoppyField: Self = Self(111037);
    pub const GoldenHelmet: Self = Self(111055);
    pub const MotherOfTwo: Self = Self(112060);
    pub const GermanByChoice: Self = Self(112059);
    pub const Tinkerer: Self = Self(112057);
    pub const Surrealist: Self = Self(112056);
    pub const StreetChansonnier: Self = Self(112055);
    pub const GoodsFraudster: Self = Self(112054);
    pub const SodaProducer: Self = Self(112053);
    pub const SeedScatterer: Self = Self(112052);
    pub const TravelAgent: Self = Self(112051);
    pub const Caregiver: Self = Self(112049);
    pub const PatternMaker: Self = Self(112047);
    pub const MasterDetective: Self = Self(112046);
    pub const Songwriter: Self = Self(112045);
    pub const MilitaryLeader: Self = Self(112039);
    pub const NeedleworkTeacher: Self = Self(112038);
    pub const FoundingFather: Self = Self(112037);
    pub const FrescoPainter: Self = Self(112035);
    pub const ObedientBrother: Self = Self(112034);
    pub const Docker: Self = Self(112033);
    pub const JourneymanThatcher: Self = Self(112032);
    pub const RiverPort: Self = Self(112030);
    pub const Archway: Self = Self(112029);
    pub const FoieGras: Self = Self(112028);
    pub const SixthSenseAcademy: Self = Self(112027);
    pub const HoveringStone: Self = Self(112026);
    pub const Saxophone: Self = Self(112025);
    pub const SmokingMantlepiece: Self = Self(112024);
    pub const Brabant: Self = Self(112105);
    pub const EndiveField: Self = Self(112106);
    pub const FarmCart: Self = Self(112101);
    pub const BelgianShepherd: Self = Self(112103);
    pub const BeguineCourtyard: Self = Self(112102);
    pub const CourtyardGarden: Self = Self(112115);
    pub const CornMaze: Self = Self(112122);
    pub const LionsMound: Self = Self(112121);
    pub const Cart: Self = Self(112112);
    pub const EbonyShoe: Self = Self(112109);
    pub const LanternWonder: Self = Self(112119);
    pub const EducationalBuilding: Self = Self(112104);
    pub const BobbinTable: Self = Self(112117);
    pub const LoveGarden: Self = Self(112120);
    pub const Towhead: Self = Self(112111);
    pub const JeneverDistillery: Self = Self(112114);
    pub const DiamondTradingPost: Self = Self(112107);
    pub const GiftTable: Self = Self(112113);
    pub const WoodenDraisine: Self = Self(112108);
    pub const FishingPier: Self = Self(113015);
    pub const WoundedVeteran: Self = Self(113012);
    pub const LandscapeDesign: Self = Self(113018);
    pub const MarriageCounselor: Self = Self(113007);
    pub const PestExterminator: Self = Self(113009);
    pub const Retirement: Self = Self(113022);
    pub const Professor: Self = Self(113010);
    pub const AngryDuck: Self = Self(113013);
    pub const Altruist: Self = Self(113002);
    pub const ChiselMaker: Self = Self(113004);
    pub const GardenersBothy: Self = Self(113016);
    pub const Contortionist: Self = Self(113005);
    pub const Spars: Self = Self(113024);
    pub const SunriseHerder: Self = Self(113011);
    pub const FertilityShrine: Self = Self(113014);
    pub const Pitchfork: Self = Self(113021);
    pub const Alchemist: Self = Self(113001);
    pub const MarketSquare: Self = Self(113019);
    pub const Geode: Self = Self(113017);
    pub const StuckCart: Self = Self(112110);
    pub const JeannekePis: Self = Self(112116);
    pub const LoversTryst: Self = Self(112124);
    pub const StableArchitect: Self = Self(112146);
    pub const HashWithFries: Self = Self(112128);
    pub const FryCook: Self = Self(112141);
    pub const Rainmaker: Self = Self(112142);
    pub const MeatSupplier: Self = Self(112150);
    pub const BirdTrap: Self = Self(112129);
    pub const RoughBaker: Self = Self(112137);
    pub const Brakelhuhner: Self = Self(112161);
    pub const NorthSeaFisherman: Self = Self(112151);
    pub const WildBoarHunt: Self = Self(112130);
    pub const RubenesqueWoman: Self = Self(112143);
    pub const CafeSinger: Self = Self(112153);
    pub const ShepherdWithFlock: Self = Self(112138);
    pub const ChansonSinger: Self = Self(112154);
    pub const Cockaigne: Self = Self(112125);
    pub const PillarBiter: Self = Self(112159);
    pub const Anatomist: Self = Self(112140);
    pub const Returnee: Self = Self(112144);
    pub const SpeculoosBakery: Self = Self(112126);
    pub const GoldWeigher: Self = Self(112158);
    pub const FlemishPatriot: Self = Self(112156);
    pub const Accountant: Self = Self(112149);
    pub const Scribbler: Self = Self(112152);
    pub const FranciscanMonk: Self = Self(112134);
    pub const Elder: Self = Self(112132);
    pub const VegetableSeller: Self = Self(112136);
    pub const TrappistBeer: Self = Self(112127);
    pub const Cosmographer: Self = Self(112139);
    pub const FarmLawyer: Self = Self(112147);
    pub const SchoolDropout: Self = Self(112145);
    pub const Chaplain: Self = Self(112157);
    pub const VirtuousHero: Self = Self(112160);
    pub const MeetingPost: Self = Self(113020);
    pub const MasterCarpenter: Self = Self(113008);
    pub const Backpacker: Self = Self(113003);
    pub const Footman: Self = Self(113006);
    pub const SparrenCastle: Self = Self(114001);
    pub const BielefeldCards: Self = Self(114002);
    pub const BakingPowder: Self = Self(114003);
    pub const Spielwiese: Self = Self(114004);
    pub const HomeZoo: Self = Self(114005);
    pub const Conspiracy: Self = Self(114006);
    pub const RavensbergerSpinningMill: Self = Self(114007);
    pub const Custard: Self = Self(114008);
    pub const Alm: Self = Self(114009);
    pub const The52ndLatitude: Self = Self(114010);
    pub const SchlachterChurch: Self = Self(114011);
    pub const Skybridge: Self = Self(114012);
    pub const WoodenButtons: Self = Self(114013);
    pub const LinenWeaver: Self = Self(114014);
    pub const Vampire: Self = Self(114015);
    pub const InstituteFounder: Self = Self(114016);
    pub const WhiteBrazilian: Self = Self(114017);
    pub const AppleMan: Self = Self(114018);
    pub const Survivalist: Self = Self(114020);
    pub const ChiefEditor: Self = Self(114021);
    pub const ProtestSinger: Self = Self(114022);
    pub const SystemsTheorist: Self = Self(114023);
    pub const MemberOfCooperative: Self = Self(114024);
    pub const ShelterInTheField: Self = Self(113023);
    pub const WitchesDanceGround: Self = Self(115059);
    pub const AbandonedWillow: Self = Self(115001);
    pub const Absinthe: Self = Self(115002);
    pub const AppleGarden: Self = Self(115004);
    pub const ArtistsGarden: Self = Self(115005);
    pub const Badger: Self = Self(115006);
    pub const Baguette: Self = Self(115007);
    pub const BarberShop: Self = Self(115008);
    pub const Bathroom: Self = Self(115009);
    pub const Brickyard: Self = Self(115011);
    pub const Camembert: Self = Self(115012);
    pub const Chameleon: Self = Self(115013);
    pub const Chocolade: Self = Self(115014);
    pub const CoffeeBreak: Self = Self(115015);
    pub const EncirclingWall: Self = Self(115018);
    pub const EveningPrayer: Self = Self(115019);
    pub const FiveRings: Self = Self(115020);
    pub const FlatHill: Self = Self(115021);
    pub const FullBottomedWig: Self = Self(115022);
    pub const Goblet: Self = Self(115023);
    pub const GoldenRose: Self = Self(115024);
    pub const GrainMillOven: Self = Self(115025);
    pub const Grotto: Self = Self(115026);
    pub const Hammock: Self = Self(115028);
    pub const HayRake: Self = Self(115029);
    pub const Homework: Self = Self(115032);
    pub const KidsCorner: Self = Self(115033);
    pub const Lighthouse: Self = Self(115035);
    pub const Sofa: Self = Self(115043);
    pub const StoneHouseReconstruction: Self = Self(115045);
    pub const TreesForTheCitizens: Self = Self(115052);
    pub const GroundPickaxePlow: Self = Self(115027);
    pub const WateringCan: Self = Self(115056);
    pub const Heatwave: Self = Self(115031);
    pub const March: Self = Self(115036);
    pub const ThreshingMachinePlow: Self = Self(115050);
    pub const StrawThatchedHut: Self = Self(115046);
    pub const PeasantsBoutique: Self = Self(115041);
    pub const RockPyramid: Self = Self(115042);
    pub const ThePortLeHavre: Self = Self(115049);
    pub const Timetable: Self = Self(115051);
    pub const WoodSaw: Self = Self(115060);
    pub const TuileriesGarden: Self = Self(115054);
    pub const WinterDeadwood: Self = Self(115058);
    pub const ParkCemetery: Self = Self(115040);
    pub const SundaySchool: Self = Self(115047);
    pub const KitchenTable: Self = Self(115034);
    pub const StoneCurator: Self = Self(110046);
    pub const FarmSchool: Self = Self(110078);
    pub const FarmSchoolGraduate: Self = Self(110020);
    pub const Almshouse: Self = Self(110056);
    pub const AppleTree: Self = Self(110058);
    pub const FreeRangeChickens: Self = Self(110083);
    pub const ForestFarmer: Self = Self(110023);
    pub const Crib: Self = Self(110072);
    pub const Downsizing: Self = Self(110075);
    pub const WormBait: Self = Self(110115);
    pub const TapestryWeaver: Self = Self(110050);
    pub const FamilyPlanner: Self = Self(110019);
    pub const Hunter: Self = Self(110032);
    pub const SlapdashRenovation: Self = Self(110107);
    pub const Permaculturist: Self = Self(110040);
    pub const AnimalNursery: Self = Self(110057);
    pub const BranchCollector: Self = Self(110007);
    pub const StorageShed: Self = Self(110110);
    pub const ExpertBuilder: Self = Self(110018);
    pub const CatLover: Self = Self(115069);
    pub const Miser: Self = Self(115094);
    pub const Reformer: Self = Self(115105);
    pub const AwardWinner: Self = Self(115064);
    pub const Benefactor: Self = Self(115065);
    pub const TowerBuilder: Self = Self(115112);
    pub const Musketeer: Self = Self(115095);
    pub const UnicycleDriver: Self = Self(115115);
    pub const FencingMaster: Self = Self(115080);
    pub const TurkeyBreeder: Self = Self(115114);
    pub const Boatswain: Self = Self(115066);
    pub const CabbageLover: Self = Self(115067);
    pub const Agrarian: Self = Self(115061);
    pub const CountryDoctor: Self = Self(115074);
    pub const ConvictNumber24601: Self = Self(115073);
    pub const CardPlayer: Self = Self(115068);
    pub const IMPLEMENTED: [Self; 1032] = [
        Self::CardPlayer,
        Self::ConvictNumber24601,
        Self::CountryDoctor,
        Self::Agrarian,
        Self::TurkeyBreeder,
        Self::FencingMaster,
        Self::Miser,
        Self::CatLover,
        Self::WitchesDanceGround,
        Self::TowerBuilder,
        Self::Benefactor,
        Self::AwardWinner,
        Self::Reformer,
        Self::ShelterInTheField,
        Self::Footman,
        Self::Backpacker,
        Self::MasterCarpenter,
        Self::MeetingPost,
        Self::Geode,
        Self::MarketSquare,
        Self::Alchemist,
        Self::Pitchfork,
        Self::FertilityShrine,
        Self::SunriseHerder,
        Self::Spars,
        Self::Contortionist,
        Self::GardenersBothy,
        Self::ChiselMaker,
        Self::Altruist,
        Self::AngryDuck,
        Self::Professor,
        Self::Retirement,
        Self::PestExterminator,
        Self::MarriageCounselor,
        Self::LandscapeDesign,
        Self::WoundedVeteran,
        Self::FishingPier,
        Self::MemberOfCooperative,
        Self::SystemsTheorist,
        Self::ProtestSinger,
        Self::ChiefEditor,
        Self::Survivalist,
        Self::AppleMan,
        Self::WhiteBrazilian,
        Self::InstituteFounder,
        Self::Vampire,
        Self::LinenWeaver,
        Self::WoodenButtons,
        Self::Skybridge,
        Self::SchlachterChurch,
        Self::The52ndLatitude,
        Self::Alm,
        Self::Custard,
        Self::RavensbergerSpinningMill,
        Self::Conspiracy,
        Self::HomeZoo,
        Self::Spielwiese,
        Self::BakingPowder,
        Self::BielefeldCards,
        Self::SparrenCastle,
        Self::CabbageLover,
        Self::Boatswain,
        Self::UnicycleDriver,
        Self::Musketeer,
        Self::KitchenTable,
        Self::SundaySchool,
        Self::ParkCemetery,
        Self::WinterDeadwood,
        Self::TuileriesGarden,
        Self::WoodSaw,
        Self::Timetable,
        Self::ThePortLeHavre,
        Self::RockPyramid,
        Self::PeasantsBoutique,
        Self::StrawThatchedHut,
        Self::ThreshingMachinePlow,
        Self::March,
        Self::Heatwave,
        Self::WateringCan,
        Self::GroundPickaxePlow,
        Self::TreesForTheCitizens,
        Self::StoneHouseReconstruction,
        Self::Sofa,
        Self::Lighthouse,
        Self::KidsCorner,
        Self::Homework,
        Self::HayRake,
        Self::Hammock,
        Self::Grotto,
        Self::GrainMillOven,
        Self::GoldenRose,
        Self::Goblet,
        Self::FullBottomedWig,
        Self::FlatHill,
        Self::FiveRings,
        Self::EveningPrayer,
        Self::EncirclingWall,
        Self::CoffeeBreak,
        Self::Chocolade,
        Self::Chameleon,
        Self::Camembert,
        Self::Brickyard,
        Self::Bathroom,
        Self::BarberShop,
        Self::Baguette,
        Self::Badger,
        Self::ArtistsGarden,
        Self::AppleGarden,
        Self::Absinthe,
        Self::AbandonedWillow,
        Self::MotherOfTwo,
        Self::GermanByChoice,
        Self::Tinkerer,
        Self::Surrealist,
        Self::StreetChansonnier,
        Self::GoodsFraudster,
        Self::SodaProducer,
        Self::SeedScatterer,
        Self::TravelAgent,
        Self::Caregiver,
        Self::PatternMaker,
        Self::MasterDetective,
        Self::Songwriter,
        Self::MilitaryLeader,
        Self::NeedleworkTeacher,
        Self::FoundingFather,
        Self::FrescoPainter,
        Self::ObedientBrother,
        Self::Docker,
        Self::JourneymanThatcher,
        Self::RiverPort,
        Self::Archway,
        Self::FoieGras,
        Self::SixthSenseAcademy,
        Self::HoveringStone,
        Self::Saxophone,
        Self::SmokingMantlepiece,
        Self::LoversTryst,
        Self::JeannekePis,
        Self::StuckCart,
        Self::WoodenDraisine,
        Self::GiftTable,
        Self::DiamondTradingPost,
        Self::JeneverDistillery,
        Self::Towhead,
        Self::LoveGarden,
        Self::BobbinTable,
        Self::EducationalBuilding,
        Self::LanternWonder,
        Self::EbonyShoe,
        Self::Cart,
        Self::LionsMound,
        Self::CornMaze,
        Self::CourtyardGarden,
        Self::BeguineCourtyard,
        Self::BelgianShepherd,
        Self::FarmCart,
        Self::EndiveField,
        Self::Brabant,
        Self::GoldenHelmet,
        Self::VirtuousHero,
        Self::Chaplain,
        Self::SchoolDropout,
        Self::FarmLawyer,
        Self::Cosmographer,
        Self::TrappistBeer,
        Self::VegetableSeller,
        Self::Elder,
        Self::FranciscanMonk,
        Self::Scribbler,
        Self::Accountant,
        Self::FlemishPatriot,
        Self::GoldWeigher,
        Self::SpeculoosBakery,
        Self::Returnee,
        Self::Anatomist,
        Self::PillarBiter,
        Self::Cockaigne,
        Self::ChansonSinger,
        Self::ShepherdWithFlock,
        Self::CafeSinger,
        Self::RubenesqueWoman,
        Self::WildBoarHunt,
        Self::NorthSeaFisherman,
        Self::Brakelhuhner,
        Self::RoughBaker,
        Self::BirdTrap,
        Self::MeatSupplier,
        Self::Rainmaker,
        Self::FryCook,
        Self::HashWithFries,
        Self::StableArchitect,
        Self::PoppyField,
        Self::JoyHouse,
        Self::Backyard,
        Self::Cypress,
        Self::SheepHerder,
        Self::CutWillows,
        Self::CrownPrince,
        Self::DancerAndSpy,
        Self::PotatoEater,
        Self::ChoirBoy,
        Self::Matchmaker,
        Self::Discoverer,
        Self::HomoLudens,
        Self::GlassesMaker,
        Self::IceSkateSharpener,
        Self::FlyingHousewife,
        Self::Suffragette,
        Self::Collector,
        Self::CanalBoatman,
        Self::Thresher,
        Self::LoveMessenger,
        Self::ProlificWriter,
        Self::Rationalist,
        Self::GrainReaper,
        Self::CheeseSeller,
        Self::Navvy,
        Self::Lawyer,
        Self::MonasticVows,
        Self::HouseBoat,
        Self::NightWatch,
        Self::CarriageTrip,
        Self::TulipField,
        Self::OxCart,
        Self::GoldenEarring,
        Self::SingleSidedPlow,
        Self::ImpossibleCrate,
        Self::ConArtist,
        Self::BeanBasket,
        Self::EastIndiaCompany,
        Self::Poorhouse,
        Self::Stockpile,
        Self::EarlyGrain,
        Self::Employer,
        Self::Canal,
        Self::Bottles,
        Self::WoodenGable,
        Self::LumberMill,
        Self::StoneBank,
        Self::WoodenShoes,
        Self::RowBoat,
        Self::MinimumWage,
        Self::Spittoon,
        Self::DutchClaypipe,
        Self::WaterHouse,
        Self::YearOfDisaster,
        Self::Parlor,
        Self::GrasshopperBundles,
        Self::ParkBench,
        Self::DwellingMound,
        Self::CheeseMarket,
        Self::LoveLetter,
        Self::VegetableGarden,
        Self::GardenWood,
        Self::FrontGarden,
        Self::Caravan,
        Self::Studio,
        Self::FishPond,
        Self::PigWallow,
        Self::RotherhamPlow,
        Self::FriendlyPastures,
        Self::Fruitcake,
        Self::ClockworkMan,
        Self::Brazier,
        Self::ResourceLender,
        Self::Bonfire,
        Self::BackyardWell,
        Self::SunriseAdmirer,
        Self::WoodWorker,
        Self::Birdcage,
        Self::BoundaryStones,
        Self::Pawnbroker,
        Self::Minimalist,
        Self::MasterStableman,
        Self::Diplomat,
        Self::CropRotator,
        Self::CovetousFarmer,
        Self::Chemist,
        Self::VillageSchool,
        Self::FenceDealer,
        Self::Politician,
        Self::Mailman,
        Self::CashCrop,
        Self::Ram,
        Self::WheelbarrowPusher,
        Self::WineCloset,
        Self::AnimalBuyer,
        Self::Cowboy,
        Self::BreadCarrier,
        Self::GrainSilo,
        Self::OakCask,
        Self::BeeKeeper,
        Self::Heiress,
        Self::LadyInWaiting,
        Self::Apprenticeship,
        Self::ChangingPlans,
        Self::HumbleFarmboy,
        Self::PettingZoo,
        Self::SteelPlow,
        Self::Remodeler,
        Self::BackDoor,
        Self::StableDeliveryman,
        Self::ReedNursery,
        Self::LivestockKeeper,
        Self::StorehouseMinder,
        Self::FishHook,
        Self::WildBreeding,
        Self::TavernKeeper,
        Self::Chef,
        Self::Raspberries,
        Self::GoldMedal,
        Self::Honeymoon,
        Self::HomeGarden,
        Self::GemHunter,
        Self::FestivalHall,
        Self::IronPlow,
        Self::BargainingBaker,
        Self::SiloGirl,
        Self::GlassblowersShop,
        Self::Kindling,
        Self::ExpertBuilder,
        Self::StorageShed,
        Self::BranchCollector,
        Self::AnimalNursery,
        Self::Permaculturist,
        Self::SlapdashRenovation,
        Self::Hunter,
        Self::FamilyPlanner,
        Self::TapestryWeaver,
        Self::WormBait,
        Self::Downsizing,
        Self::Crib,
        Self::ForestFarmer,
        Self::FreeRangeChickens,
        Self::AppleTree,
        Self::Almshouse,
        Self::FarmSchoolGraduate,
        Self::FarmSchool,
        Self::StoneCurator,
        Self::Cookies,
        Self::Attic,
        Self::Hoarder,
        Self::Borrower,
        Self::SundayWorker,
        Self::VillageFool,
        Self::EdibleRoots,
        Self::Contractor,
        Self::HedgeMaster,
        Self::FoodConnoisseur,
        Self::Godfather,
        Self::Ruins,
        Self::OpenGate,
        Self::CloisterDweller,
        Self::Keys,
        Self::Opportunist,
        Self::SharedWall,
        Self::LateSleeper,
        Self::Mooch,
        Self::MasterBakersApprentice,
        Self::IrrigationCanal,
        Self::PeltRoof,
        Self::Scythe,
        Self::WinterGarden,
        Self::OldestOccupation,
        Self::LateBloomer,
        Self::Remodeling,
        Self::Headmaster,
        Self::Miner,
        Self::BountifulHarvest,
        Self::JobSeeker,
        Self::PondWatchman,
        Self::FishSeller,
        Self::BakingField,
        Self::Pilgrim,
        Self::AlternativeDesigner,
        Self::HarvestFeast,
        Self::FishFarm,
        Self::Vegetarian,
        Self::TaxCollector,
        Self::EarlyRiser,
        Self::BarteringHut,
        Self::HiredHelpers,
        Self::BeerMuseum,
        Self::Chronicle,
        Self::GrainLover,
        Self::PineForest,
        Self::AnimalFarm,
        Self::FoodCritic,
        Self::Hammer,
        Self::Paddocks,
        Self::Astronomer,
        Self::Mathematician,
        Self::StoneCrane,
        Self::Gimlet,
        Self::PearlSeeker,
        Self::ResourceCollector,
        Self::Freeloader,
        Self::Hobbyist,
        Self::Ringmaster,
        Self::StoneTrader,
        Self::Glutton,
        Self::Birthstone,
        Self::GrainMarket,
        Self::Almanac,
        Self::Artisan,
        Self::GlassBlower,
        Self::PrivateSchool,
        Self::Stonepiler,
        Self::Corral,
        Self::CowBell,
        Self::Sheepdog,
        Self::ClayStarter,
        Self::HolidayPresent,
        Self::TreeHouse,
        Self::Auctioneer,
        Self::BeehiveOven,
        Self::MeatPie,
        Self::PumpkinPie,
        Self::Inventor,
        Self::AnimalFarmer,
        Self::Grump,
        Self::Dunghill,
        Self::HorseBarn,
        Self::SeasonalPlants,
        Self::BakersDaughter,
        Self::CarrotCakeBaker,
        Self::Helper,
        Self::Understudy,
        Self::Acreage,
        Self::TurnipField,
        Self::PottersWheel,
        Self::PrivateMarket,
        Self::SheepMarket,
        Self::SheepskinRug,
        Self::Sickle,
        Self::CarrotFarmer,
        Self::FishermansApprentice,
        Self::Businesswoman,
        Self::ExtraEffort,
        Self::ItinerantLaborers,
        Self::SeedMaster,
        Self::VillageFarmer,
        Self::Golem,
        Self::VenusFigure,
        Self::Bible,
        Self::HungerWall,
        Self::Hero,
        Self::Bureaucrat,
        Self::Chapel,
        Self::Nicholas,
        Self::Bagpiper,
        Self::WeekendWorker,
        Self::Governor,
        Self::Robber,
        Self::FiveYearPlan,
        Self::Schoolhouse,
        Self::Seeress,
        Self::Snitch,
        Self::WineCellar,
        Self::TeacherOfNations,
        Self::GoldenHands,
        Self::WagonFort,
        Self::HopsField,
        Self::OnlyChild,
        Self::BeerFestival,
        Self::JackOfAllTrades,
        Self::Therapist,
        Self::Waltzer,
        Self::GuestWorker,
        Self::EmergencyHousing,
        Self::FamilySingers,
        Self::StyrianOak,
        Self::SkiInstructor,
        Self::Neutrality,
        Self::OpinionLeader,
        Self::Vineyard,
        Self::CompulsoryEducation,
        Self::CoffeeHouse,
        Self::BigBacker,
        Self::ActionArtist,
        Self::ChildProdigy,
        Self::SchnitzelMallet,
        Self::Lederhosen,
        Self::Spielefest,
        Self::LovableVagabond,
        Self::StumpJumpPlow,
        Self::MailCoachDriver,
        Self::DanceInstructor,
        Self::Sower,
        Self::Herald,
        Self::Scarecrow,
        Self::GiantPumpkin,
        Self::MotherOfTwins,
        Self::SeedTrader,
        Self::PumpkinOil,
        Self::DozingBull,
        Self::Maypole,
        Self::Barbecue,
        Self::Taxidermist,
        Self::VillageBeauty,
        Self::Keg,
        Self::Gentleman,
        Self::WoodCarver,
        Self::Acrobat,
        Self::Countryman,
        Self::TravelingSalesman,
        Self::Educator,
        Self::BrushwoodRoof,
        Self::BrushwoodCollector,
        Self::FrameBuilder,
        Self::Veterinarian,
        Self::Manufacturer,
        Self::AnimalTrainer,
        Self::MarketWoman,
        Self::AnimalBreeder,
        Self::WetNurse,
        Self::PerpetualStudent,
        Self::Clapper,
        Self::Tanner,
        Self::BasinMaker,
        Self::Pelts,
        Self::SpitRoast,
        Self::Smallholder,
        Self::Broom,
        Self::Yoke,
        Self::OxTeam,
        Self::Magician,
        Self::CattleBreeder,
        Self::Forester,
        Self::LiquidManure,
        Self::SleepingCorner,
        Self::HouseGoat,
        Self::ForestPasture,
        Self::AnimalTamer,
        Self::ClayHutExtension,
        Self::SwingPlough,
        Self::CrookedPlough,
        Self::Chamberlain,
        Self::Taster,
        Self::Lasso,
        Self::WoodBuyer,
        Self::ReedBuyer,
        Self::StoneBuyer,
        Self::Copse,
        Self::Spinney,
        Self::NetFisherman,
        Self::Guest,
        Self::ReedHut,
        Self::HolidayHouse,
        Self::PigBreeder,
        Self::ShepherdsCrook,
        Self::HideFarmer,
        Self::Fieldsman,
        Self::CornStorehouse,
        Self::PlanterBox,
        Self::PigCatcher,
        Self::WildlifeReserve,
        Self::WellBuilder,
        Self::ClayPlasterer,
        Self::Fisherman,
        Self::Ratcatcher,
        Self::TenantFarmer,
        Self::BrushMaker,
        Self::AnimalKeeper,
        Self::Stablemaster,
        Self::HeadOfTheFamily,
        Self::FieldWarden,
        Self::MasterForester,
        Self::ClayDigger,
        Self::Juggler,
        Self::MiniPasture,
        Self::HedgeKeeper,
        Self::Sawhorse,
        Self::RidingPlough,
        Self::TurnwrestPlow,
        Self::MoldboardPlough,
        Self::Harrow,
        Self::Punner,
        Self::WritingDesk,
        Self::Merchant,
        Self::WaterMill,
        Self::Layabout,
        Self::Businessman,
        Self::AnimalYard,
        Self::DrinkingTrough,
        Self::Mason,
        Self::Manure,
        Self::AnimalFeed,
        Self::Gardener,
        Self::HarvestHelper,
        Self::Beanfield,
        Self::LettucePatch,
        Self::PotatoDibber,
        Self::MadonnaStatue,
        Self::MasterBuilder,
        Self::HobbyFarmer,
        Self::Bust,
        Self::ShepherdsPipe,
        Self::Shepherd,
        Self::Basket,
        Self::MushroomCollector,
        Self::Storyteller,
        Self::Dancer,
        Self::Field,
        Self::Stable,
        Self::StoneHouseExtension,
        Self::WoodenHutExtension,
        Self::Tavern,
        Self::ChurchWarden,
        Self::ClayDeposit,
        Self::Alms,
        Self::Hayrick,
        Self::Haystack,
        Self::StarMeal,
        Self::ButterChurn,
        Self::GrainFarmer,
        Self::PancakePan,
        Self::SmallFarmer,
        Self::LandscapePainter,
        Self::Freemason,
        Self::PicnicOnGrass,
        Self::PipeSmoker,
        Self::Digger,
        Self::VillageDruid,
        Self::Magnate,
        Self::FarmersBall,
        Self::Environmentalist,
        Self::UnusualArchitecture,
        Self::AnimalHolder,
        Self::Hermit,
        Self::TileMaker,
        Self::Apprentice,
        Self::Architect,
        Self::Brewer,
        Self::OysterEater,
        Self::Schoolmaster,
        Self::Autodidact,
        Self::MinkBreeder,
        Self::LeftWinger,
        Self::Maidservant,
        Self::SalvationArmyOfficer,
        Self::Companion,
        Self::KitchenMaid,
        Self::Plumber,
        Self::FarmersDaughter,
        Self::WitchOfHaarlem,
        Self::FreedomFighter,
        Self::Knight,
        Self::BasketmakersSon,
        Self::Gauger,
        Self::WellInspector,
        Self::ArdennesForest,
        Self::AmusementPark,
        Self::Orchard,
        Self::PlumPatch,
        Self::UndisturbedPond,
        Self::Spindle,
        Self::Harbormaster,
        Self::Trickster,
        Self::LampOil,
        Self::MilkJug,
        Self::Ditch,
        Self::BeachChair,
        Self::NlCornSheaf,
        Self::DistantPrincess,
        Self::ClothMerchant,
        Self::General,
        Self::WomanWeighingPearls,
        Self::Harlequin,
        Self::WashWoman,
        Self::WoodGleaner,
        Self::Ministry,
        Self::BrewingKiln,
        Self::TruffleDigger,
        Self::OverseersSon,
        Self::Barracks,
        Self::WoodCutter,
        Self::Winterer,
        Self::Porter,
        Self::Engraver,
        Self::ArtDirector,
        Self::Powerbroker,
        Self::SausageGrinder,
        Self::StoneCarversHall,
        Self::WaterStudio,
        Self::PotteryMaker,
        Self::Fireplace2,
        Self::Fireplace3,
        Self::CookingHearth4,
        Self::CookingHearth5,
        Self::ClayOven,
        Self::StoneOven,
        Self::Joinery,
        Self::Pottery,
        Self::BasketmakersWorkshop,
        Self::Well,
        Self::FishingRod,
        Self::HalfTimberedHouse,
        Self::Manger,
        Self::Clogs,
        Self::BakersOven,
        Self::Raft,
        Self::GypsyCrock,
        Self::Spices,
        Self::BuildingMaterial,
        Self::MarketStall,
        Self::SimpleFireplace,
        Self::WoodFiredOven,
        Self::BakersKitchen,
        Self::VillageWell,
        Self::StrawberryPatch,
        Self::Bakehouse,
        Self::WeeklyMarket,
        Self::Lumber,
        Self::Bookshelf,
        Self::MinorCookingHearth,
        Self::CornSheaf,
        Self::HerbGarden,
        Self::BreadPaddle,
        Self::Canoe,
        Self::CarpPond,
        Self::ReedPond,
        Self::GrainCart,
        Self::FeedPellets,
        Self::HandMill,
        Self::Woodcutter,
        Self::ClayDeliveryman,
        Self::ReedCollector,
        Self::WoodCollector,
        Self::AnimalPen,
        Self::CornScoop,
        Self::HelpfulNeighbors,
        Self::FruitTree,
        Self::PrivateForest,
        Self::SackCart,
        Self::Quarry,
        Self::StoneTongs,
        Self::Dovecote,
        Self::CattleMarket,
        Self::GoosePond,
        Self::ChickenCoop,
        Self::CookingCorner,
        Self::Flagon,
        Self::SeedSeller,
        Self::DuckPond,
        Self::Beehive,
        Self::Granary,
        Self::Sawmill,
        Self::SwanLake,
        Self::BoarBreeding,
        Self::StoneCart,
        Self::StoneExchange,
        Self::LandAgent,
        Self::MasterBaker,
        Self::Mendicant,
        Self::Baker,
        Self::MasterBrewer,
        Self::Undergardener,
        Self::Conjurer,
        Self::StreetMusician,
        Self::SeasonalWorker,
        Self::Greengrocer,
        Self::CattleWhisperer,
        Self::MasterShepherd,
        Self::Swineherd,
        Self::Stableman,
        Self::Stockman,
        Self::FieldWorker,
        Self::CornProfiteer,
        Self::Sycophant,
        Self::SocialClimber,
        Self::FarmSteward,
        Self::AdoptiveParents,
        Self::Lover,
        Self::Midwife,
        Self::Cowherd,
        Self::MarketCrier,
        Self::SheepWhisperer,
        Self::Outrider,
        Self::FenceBuilder,
        Self::FenceOverseer,
        Self::FencePlacer,
        Self::FenceDeliveryman,
        Self::PigWhisperer,
        Self::SchnapsDistiller,
        Self::Windmill,
        Self::FishTrap,
        Self::ReedExchange,
        Self::ClayPit,
        Self::BerryPicker,
        Self::Turner,
        Self::MeatSeller,
        Self::DockWorker,
        Self::Basketmaker,
        Self::ClayFirer,
        Self::ClaySeller,
        Self::Quarryman,
        Self::ClassicStoneCarrier,
        Self::Potter,
        Self::Butcher,
        Self::StoneCarver,
        Self::Cabinetmaker,
        Self::WoodDeliveryman,
        Self::WoodDistributor,
        Self::Tinsmith,
        Self::StorehouseClerk,
        Self::StorehouseKeeper,
        Self::Weaver,
        Self::Guildmaster,
        Self::Millstone,
        Self::ClayMixer,
        Self::ClayWorker,
        Self::LandingNet,
        Self::WoodCart,
        Self::BreadSeller,
        Self::CharcoalBurner,
        Self::Patron,
        Self::Slaughterhouse,
        Self::Slaughterman,
        Self::Rake,
        Self::WoodenPath,
        Self::ClayPath,
        Self::PavedRoad,
        Self::WoodenStrongbox,
        Self::Horse,
        Self::Mansion,
        Self::Farmer,
        Self::Pastor,
        Self::Grocer,
        Self::YeomanFarmer,
        Self::EstateManager,
        Self::Tutor,
        Self::WoodenHutBuilder,
        Self::LordOfTheManor,
        Self::Braggart,
        Self::OrganicFarmer,
        Self::SchnapsDistillery,
        Self::Brewery,
        Self::ResourceSeller,
        Self::Pieceworker,
        Self::Academic,
        Self::Cook,
        Self::BakingTray,
        Self::Ceramics,
        Self::Axe,
        Self::Carpenter,
        Self::ClaySupports,
        Self::Conservator,
        Self::ClayRoof,
        Self::BuildersTrowel,
        Self::StoneBreaker,
        Self::Renovator,
        Self::Stonecutter,
        Self::Thatcher,
        Self::Ladder,
        Self::StrawThatchedRoof,
        Self::Bricklayer,
        Self::Outhouse,
        Self::Chief,
        Self::ChiefDaughter,
        Self::Reeve,
        Self::VillageElder,
        Self::Constable,
        Self::HouseSteward,
        Self::MilkingStool,
        Self::Loom,
        Self::MilkingHand,
        Self::Greenhouse,
        Self::Maid,
        Self::Manservant,
        Self::ClayHutBuilder,
        Self::WaterCarrier,
        Self::ShepherdBoy,
        Self::AnimalHandler,
        Self::Foreman,
        Self::Plane,
        Self::WoodenCrane,
        Self::AnimalDealer,
        Self::SheepFarmer,
        Self::HutBuilder,
        Self::PloughDriver,
        Self::FieldWatchman,
        Self::Groom,
        Self::Scholar,
        Self::Ploughman,
        Self::Bard,
        Self::ReedBeds,
        Self::StoneKitchen,
        Self::VegetableScoop,
        Self::WoodenBridge,
        Self::ApplePicker,
        Self::BuriedTreasure,
        Self::MountainCave,
        Self::Steamer,
        Self::Bookcase,
        Self::Excavator,
        Self::CloisterRuins,
        Self::Diary,
        Self::TripToTheLake,
        Self::VegetableHarvest,
        Self::GrainSpeculator,
        Self::Singer,
        Self::StoneCarrier,
        Self::FarmersMarket,
        Self::MagicBeans,
        Self::ReedSale,
        Self::DiamondMine,
        Self::FlowerPot,
        Self::LargeGreenhouse,
        Self::HerringPot,
        Self::Underbrush,
        Self::PulleyWell,
        Self::DutchMountain,
        Self::Barge,
        Self::Game,
        Self::SunFarmer,
        Self::FamilyCounselor,
        Self::Amazon,
        Self::Stage,
        Self::Brook,
        Self::HobbyMathematician,
        Self::FounderOfTheOrder,
        Self::Priest,
        Self::Recluse,
        Self::Necklace,
        Self::AnimalWelfarist,
        Self::CattleDealer,
        Self::ChildCareWorker,
        Self::DoveHunter,
        Self::DrawingGenius,
        Self::DrinkerOfAbsinthe,
        Self::Fiddler,
        Self::GoodFriend,
        Self::SailboatConstructor,
        Self::StageStar,
        Self::PasteurizationExpert,
        Self::CowboyAndMother,
        Self::GardeningEnthusiast,
        Self::Mastermind,
        Self::Prefect,
        Self::SculptorsSon,
        Self::Prosecutor,
        Self::DebtCollector,
        Self::WritingManiac,
        Self::Harvester,
        Self::HeadOfTheRevolution,
        Self::ImmigrantsSon,
        Self::Journeyman,
        Self::LandscapeGardener,
        Self::LemonTrader,
        Self::ManualLabourer,
        Self::MartialArtist,
        Self::Oceanographer,
        Self::ParquetSetter,
        Self::PearPeeler,
        Self::Stroller,
        Self::WealthiestEuropean,
        Self::WoodGatherers,
        Self::Workaholic,
        Self::Engineer,
        Self::DutchWindmill,
        Self::ClutchDrive,
        Self::BeggingLetter,
        Self::BeerTable,
        Self::BeerParlor,
        Self::ComicShop,
        Self::SteamEngine,
        Self::BowlerHat,
        Self::FrankiPile,
        Self::IslandsOfPeace,
        Self::CastIronOven,
        Self::IdealLandscape,
        Self::CatTongue,
        Self::NoSonOfMan,
        Self::NoPotato,
        Self::GreyMatter,
        Self::LaGraceFountain,
        Self::MarketFountain,
        Self::MarlyMachine,
        Self::MaterneJam,
        Self::PilgrimageSite,
        Self::CarrotMuseum,
        Self::ServingMaid,
        Self::ClearCutting,
        Self::DebrisDealer,
        Self::HillFarmer,
        Self::JunkRoom,
        Self::Doula,
        Self::OldMaster,
        Self::Grafter,
        Self::FieldMessenger,
        Self::GovernorGeneral,
        Self::GrandPensionary,
        Self::Investor,
        Self::CheeseCarrier,
        Self::MilkingShed,
        Self::Rancher,
        Self::BigBangTheorist,
        Self::PloughmansAssistant,
        Self::HighClassCourtesan,
        Self::Pulley,
        Self::MigrantWorkers,
        Self::SeedSpreader,
        Self::Shovel,
        Self::RacingStableManager,
        Self::Trailblazer,
        Self::ThreshingBoard,
        Self::Flail,
        Self::PloughMaker,
        Self::HoeMaker,
        Self::GardeningTools,
        Self::FenceHelper,
        Self::BuildingTycoon,
        Self::PlentifulFields,
        Self::Puppeteer,
        Self::Cooper,
        Self::Portrait,
        Self::Ranch,
        Self::GameDesigner,
        Self::CubeCutter,
        Self::Wintercrafter,
        Self::Botanist,
        Self::Serf,
        Self::ErrantOven,
        Self::Lutenist,
        Self::PotatoHarvester,
        Self::Hayloft,
        Self::DrainedPond,
        Self::PrizeWinningSheep,
        Self::GrainHarvester,
        Self::ParForceHunting,
    ];
    pub const MAJORS: [Self; 10] = [
        Self::Fireplace2,
        Self::Fireplace3,
        Self::CookingHearth4,
        Self::CookingHearth5,
        Self::ClayOven,
        Self::StoneOven,
        Self::Joinery,
        Self::Pottery,
        Self::BasketmakersWorkshop,
        Self::Well,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_physical_identity_round_trips_without_admitting_numeric_gaps() {
        let mut ids = BTreeSet::new();
        for id in CardId::ALL {
            assert!(ids.insert(id));
            assert_eq!(CardId::try_from(id.numeric()).unwrap(), id);
            assert_eq!(id.to_string().parse::<CardId>().unwrap(), id);
            assert_eq!(
                serde_json::from_value::<CardId>(serde_json::to_value(id).unwrap()).unwrap(),
                id
            );
            assert_eq!(metadata(id).id, id);
        }
        assert_eq!(ids.len(), 1033);
        assert!(CardId::try_from(101312).is_ok());
        assert!(CardId::try_from(101313).is_err());
        assert!(CardId::try_from(101336).is_err());
        assert!(CardId::try_from(101337).is_ok());
        assert!(CardId::try_from(108001).is_ok());
        assert!(CardId::try_from(104001).is_err());
        assert!(CardId::try_from(106001).is_err());
    }

    #[test]
    fn external_identity_and_deck_inputs_are_strict() {
        for invalid in [
            "101001",
            "null",
            "{}",
            "\"0101001\"",
            "\"+101001\"",
            "\" 101001\"",
            "\"101001 \"",
            "\"101313\"",
        ] {
            assert!(
                serde_json::from_str::<CardId>(invalid).is_err(),
                "{invalid}"
            );
        }
        assert_eq!(
            serde_json::to_string(&CardId::Fireplace2).unwrap(),
            "\"101001\""
        );
        assert_eq!(serde_json::from_str::<Deck>("\"e\"").unwrap(), Deck::E);
        assert_eq!(serde_json::from_str::<Deck>("\"fr\"").unwrap(), Deck::Fr);
        assert_eq!(
            serde_json::from_str::<Deck>("\"epsilon\"").unwrap(),
            Deck::Epsilon
        );
        for invalid in ["\"E\"", "\"x\"", "\"moor\"", "1"] {
            assert!(serde_json::from_str::<Deck>(invalid).is_err());
        }
    }

    #[test]
    fn complete_deck_pools_are_distinct_from_executable_catalog() {
        let counts = Deck::BASE.map(|deck| {
            let entries: Vec<_> = all_metadata()
                .iter()
                .filter(|m| m.deck == Some(deck))
                .collect();
            (
                entries
                    .iter()
                    .filter(|m| m.kind == CardKind::MinorImprovement)
                    .count(),
                entries
                    .iter()
                    .filter(|m| {
                        m.kind == CardKind::Occupation && m.min_players.is_some_and(|n| n <= 5)
                    })
                    .count(),
            )
        });
        assert_eq!(counts, [(53, 73), (43, 48), (43, 48)]);
        assert_eq!(Deck::ALL_ACTIVE.len(), 18);
        assert_eq!(all_metadata().len(), 1033);
        assert_eq!(CardId::IMPLEMENTED.len(), 1032);
        assert_eq!(CardId::MAJORS.len(), 10);
        assert_eq!(
            CardId::IMPLEMENTED
                .iter()
                .filter(|&&id| metadata(id).deck == Some(Deck::E))
                .count(),
            126
        );

        assert_eq!(
            CardId::IMPLEMENTED
                .iter()
                .filter(|&&id| metadata(id).deck == Some(Deck::I))
                .count(),
            91
        );
        assert_eq!(
            CardId::IMPLEMENTED
                .iter()
                .filter(|&&id| metadata(id).deck == Some(Deck::K))
                .count(),
            91
        );
        for (deck, occupations, minors) in [
            (Deck::Alpha, 11, 12),
            (Deck::Beta, 11, 12),
            (Deck::Gamma, 11, 12),
            (Deck::Epsilon, 11, 12),
            (Deck::Nl, 60, 60),
            (Deck::Wa, 30, 30),
            (Deck::Fl, 30, 31),
            (Deck::Fr, 60, 60),
            (Deck::Bi, 11, 13),
            (Deck::P, 12, 12),
            (Deck::O, 12, 12),
            (Deck::Cz, 12, 12),
            (Deck::Z, 12, 12),
        ] {
            let expected: std::collections::BTreeSet<_> = all_metadata()
                .iter()
                .filter(|entry| entry.deck == Some(deck))
                .map(|entry| entry.id)
                .collect();
            let implemented: std::collections::BTreeSet<_> = CardId::IMPLEMENTED
                .iter()
                .copied()
                .filter(|&id| metadata(id).deck == Some(deck))
                .collect();
            assert_eq!(implemented, expected, "{deck:?} card IDs differ");
            assert_eq!(implemented.len(), occupations + minors);
            for (kind, count) in [
                (CardKind::Occupation, occupations),
                (CardKind::MinorImprovement, minors),
            ] {
                assert_eq!(
                    implemented
                        .iter()
                        .filter(|&&id| metadata(id).kind == kind)
                        .count(),
                    count
                );
            }
        }
        assert_eq!(metadata(CardId::LovableVagabond).min_players, Some(1));
        assert_eq!(metadata(CardId::Fieldsman).min_players, Some(1));
        assert_eq!(
            metadata(CardId::PlanterBox).kind,
            CardKind::MinorImprovement
        );
        assert_eq!(
            CardId::IMPLEMENTED
                .iter()
                .filter(|&&id| metadata(id).kind == CardKind::Occupation)
                .count(),
            523
        );
        assert_eq!(
            CardId::IMPLEMENTED
                .iter()
                .filter(|&&id| metadata(id).kind == CardKind::MinorImprovement)
                .count(),
            499
        );
        assert_eq!(CardId::IMPLEMENTED.len() - CardId::MAJORS.len(), 1022);
        for id in CardId::MAJORS {
            assert_eq!(metadata(id).kind, CardKind::MajorImprovement);
        }
        let field = CardId::try_from(101011).unwrap();
        assert_eq!(metadata(field).kind, CardKind::MinorImprovement);
        assert!(CardId::IMPLEMENTED.contains(&field));
    }

    #[test]
    fn card_icon_metadata_covers_the_corrected_baking_improvement() {
        assert!(has_bread_icon(CardId::BeehiveOven));
        assert!(!has_pan_icon(CardId::BeehiveOven));
        assert!(has_bread_icon(CardId::CookingHearth4));
        assert!(has_pan_icon(CardId::CookingHearth4));
        assert!(!has_bread_icon(CardId::Field));
        assert!(!has_pan_icon(CardId::Field));
    }
}
