//! Building materials in the printed prices of minor improvements that can be dealt
//! before their rules are executable. Only card IDs and material types are retained.
use crate::{CardId, Good, cards};

pub(crate) fn minor_building_materials(card: CardId) -> impl Iterator<Item = Good> {
    let definition = cards::card(card).ok();
    MATERIALS.into_iter().filter_map(move |(good, ids)| {
        definition
            .as_ref()
            .map_or_else(
                || ids.binary_search(&card.numeric()).is_ok(),
                |definition| definition.cost.contains_printed_resource(good),
            )
            .then_some(good)
    })
}

const MATERIALS: [(Good, &[u32]); 4] = [
    (
        Good::Wood,
        &[
            110056, 110057, 110058, 110072, 110078, 110083, 111006, 111011, 111015, 111016, 111024,
            111028, 111032, 111035, 111036, 111039, 111040, 111046, 111053, 111055, 111056, 111057,
            112101, 112107, 112108, 112109, 112112, 112113, 112115, 112117, 112126, 112129, 113015,
            113016, 113019, 113020, 113021, 113023, 114001, 114005, 114010, 114011, 114013, 115008,
            115020, 115023, 115027, 115028, 115029, 115035, 115050, 115052, 115054, 115060,
        ],
    ),
    (
        Good::Clay,
        &[
            110107, 111005, 111008, 111030, 111043, 111046, 111052, 112029, 112102, 112104, 112107,
            112114, 112121, 112126, 113020, 113023, 114001, 114005, 114011, 115006, 115015, 115025,
        ],
    ),
    (
        Good::Reed,
        &[
            110056, 110078, 111005, 111020, 111052, 111059, 112104, 113016, 113023, 115008, 115032,
            115033, 115043,
        ],
    ),
    (
        Good::Stone,
        &[
            110107, 111008, 111018, 111049, 111052, 111057, 112024, 112102, 112114, 112115, 112116,
            113014, 113021, 114001, 114010, 114011, 115018, 115020, 115025, 115031, 115035, 115045,
            115054,
        ],
    ),
];
