//! Printed board geometry and the actual placement of player-count action cards.
use crate::card_table::CardPlayHistory;
use crate::cards::PersonPlacementDestination;
use crate::occupation_sources::RuleSource;
use crate::rounds::{LifecycleEffect, LifecycleStep};
use crate::*;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum PersonPairSource {
    CardRule(RuleSource),
    Visit {
        comic_shop: crate::action_spaces::ComicShopPass,
    },
}
impl PersonPairSource {
    pub(crate) fn user(self) -> usize {
        match self {
            Self::CardRule(source) => source.user(),
            Self::Visit { comic_shop } => comic_shop.user,
        }
    }

    #[cfg(test)]
    pub(crate) fn card(self) -> CardId {
        match self {
            Self::CardRule(source) => source.card(),
            Self::Visit { comic_shop } => comic_shop.source.card,
        }
    }

    #[cfg(test)]
    pub(crate) fn activation_event_id(self) -> u64 {
        match self {
            Self::CardRule(source) => source.activation_event_id(),
            Self::Visit { comic_shop } => comic_shop.source.activation_event_id,
        }
    }
}

pub const GREEN_ACTIONS: [&str; 6] = [
    "p5_reed_stone_wood",
    "p5_take_animals",
    "p5_build_room_or_traveling_players",
    "p5_occupation_or_family_growth",
    "p5_wood_4",
    "p5_clay_3",
];
pub(crate) const FIXED_LEFT: [&str; 6] = [
    "build_rooms_or_stables",
    "starting_player",
    "grain_seeds",
    "plow_field",
    "occupation",
    "day_laborer",
];

pub fn adjacent_on_same_board(
    first: &str,
    second: &str,
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> bool {
    cards::same_board_neighbors(first, second, rounds, green)
}
pub(crate) fn adjacent_to_occupied_family_growth(
    action_space: &str,
    occupied_spaces: &[&str],
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> bool {
    occupied_spaces.iter().any(|&space| {
        // The two round cards qualify even if an effect changes their positions.
        matches!(
            space,
            "family_growth_then_minor" | "family_growth_without_room"
        ) && cards::topology_edge(action_space, space, rounds, green)
    })
}

/// Equal dimensions and contiguous coordinates model the classic printed layout.
/// Board seams do not break a line; a differently sized intervening space does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct ActionRectangle {
    left: u8,
    top: u8,
    height: u8,
}
fn line_rectangle(space: &str, rounds: &[String], green: &[String; 6]) -> Option<ActionRectangle> {
    let rectangle = |left, top, height| ActionRectangle { left, top, height };
    if let Some(index) = FIXED_LEFT.iter().position(|&id| id == space) {
        return Some(rectangle(2, index as u8, 1));
    }
    if let Some(index) = green.iter().position(|id| id == space) {
        return Some(rectangle((index % 2) as u8, (index / 2 * 2) as u8, 2));
    }
    if let Some(index) = ["forest", "clay_pit", "reed_bank", "fishing"]
        .iter()
        .position(|&id| id == space)
    {
        return Some(rectangle(3, index as u8 + 2, 1));
    }
    let index = rounds.iter().position(|id| id == space)?;
    Some(match index {
        0 => rectangle(3, 0, 2),
        1..=3 => rectangle(4, (index as u8 - 1) * 2, 2),
        4..=6 => rectangle(5, (index as u8 - 4) * 2, 2),
        7..=12 => rectangle(6 + (index as u8 - 7) / 2, (index as u8 - 7) % 2 * 2, 2),
        13 => rectangle(9, 0, 2),
        _ => return None,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionIntersection {
    pub column: u8,
    pub row: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct ActionRoad([ActionRectangle; 2]);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadChoice {
    pub first: String,
    pub second: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnicycleRoadObservation {
    pub owner: usize,
    pub road: RoadChoice,
}

pub(crate) fn unicycle_road_cost() -> Inventory {
    goods(&[(Good::Stone, 1)])
}

pub(crate) fn intersection_spaces<'a>(
    intersection: ActionIntersection,
    rounds: &'a [String],
    green: &'a [String; 6],
) -> Option<[&'a str; 4]> {
    let ActionIntersection { column, row } = intersection;
    let (left, top) = (column.checked_sub(1)?, row.checked_sub(1)?);
    let mut corners = [None; 4];
    for space in FIXED_LEFT
        .into_iter()
        .chain(["forest", "clay_pit", "reed_bank", "fishing"])
        .chain(green.iter().map(String::as_str))
        .chain(rounds.iter().map(String::as_str))
    {
        let Some(rectangle) = line_rectangle(space, rounds, green) else {
            continue;
        };
        for (index, (x, y)) in [(left, top), (column, top), (left, row), (column, row)]
            .into_iter()
            .enumerate()
        {
            if rectangle.left == x && (rectangle.top..rectangle.top + rectangle.height).contains(&y)
            {
                corners[index] = Some(space);
            }
        }
    }
    let [Some(tl), Some(tr), Some(bl), Some(br)] = corners else {
        return None;
    };
    let adjacent = |a, b| cards::topology_edge(a, b, rounds, Some(green));
    // At an offset board seam, a shared edge with a diagonal space rules out a four-way junction.
    (adjacent(tl, tr)
        && adjacent(bl, br)
        && adjacent(tl, bl)
        && adjacent(tr, br)
        && !adjacent(tl, br)
        && !adjacent(tr, bl))
    .then_some([tl, tr, bl, br])
}

pub fn equal_size_line_points(
    spaces: &[String],
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> u32 {
    equal_size_line_scores(spaces, rounds, green).disjoint
}

#[derive(Default)]
pub(crate) struct LineScores {
    pub(crate) single: u32,
    disjoint: u32,
}

pub(crate) fn equal_size_line_scores(
    spaces: &[String],
    rounds: &[String],
    green: Option<&[String; 6]>,
) -> LineScores {
    let default = GREEN_ACTIONS.map(str::to_owned);
    let occupied: BTreeSet<_> = spaces
        .iter()
        .filter_map(|space| line_rectangle(space, rounds, green.unwrap_or(&default)))
        .collect();
    best_line_scores(occupied)
}

fn best_line_scores(mut remaining: BTreeSet<ActionRectangle>) -> LineScores {
    if remaining.len() < 3 {
        return LineScores::default();
    }
    // The first remaining space can only start a line, so skipping it also covers
    // layouts where using it would block a more valuable crossing line.
    let start = remaining.pop_first().expect("at least three spaces");
    let mut best = best_line_scores(remaining.clone());
    for (dx, dy) in [(1, 0), (0, start.height)] {
        let mut outside = remaining.clone();
        for offset in 1..=4 {
            let next = ActionRectangle {
                left: start.left + offset * dx,
                top: start.top + offset * dy,
                height: start.height,
            };
            if !outside.remove(&next) {
                break;
            }
            if offset >= 2 {
                let points = [1, 3, 5][usize::from(offset - 2)];
                best.single = best.single.max(points);
                best.disjoint = best
                    .disjoint
                    .max(points + best_line_scores(outside.clone()).disjoint);
            }
        }
    }
    best
}
impl Game {
    fn board_road(&self, first: &str, second: &str, green: &[String; 6]) -> Option<ActionRoad> {
        if !cards::topology_edge(first, second, &self.round_order, Some(green)) {
            return None;
        }
        let mut endpoints = [
            line_rectangle(first, &self.round_order, green)?,
            line_rectangle(second, &self.round_order, green)?,
        ];
        endpoints.sort_unstable();
        Some(ActionRoad(endpoints))
    }

    fn visible_board_roads(&self) -> Vec<(RoadChoice, ActionRoad)> {
        let default = GREEN_ACTIONS.map(str::to_owned);
        let green = self.green_action_layout().unwrap_or(&default);
        let mut spaces: Vec<_> = self
            .state
            .spaces
            .iter()
            .filter(|space| matches!(space.source, action_spaces::ActionSpaceSource::Board))
            .map(|space| space.id.as_str())
            .collect();
        spaces.sort_unstable();
        spaces
            .iter()
            .enumerate()
            .flat_map(|(index, &first)| {
                spaces[index + 1..].iter().filter_map(move |&second| {
                    let road = self.board_road(first, second, green)?;
                    Some((
                        RoadChoice {
                            first: first.to_owned(),
                            second: second.to_owned(),
                        },
                        road,
                    ))
                })
            })
            .collect()
    }

    pub(crate) fn unicycle_road_choices(&self, player: usize) -> Vec<RoadChoice> {
        let personal = &self.state.players[player].inventory;
        if self.available_fence_pieces(player, None) == 0
            || self
                .fraudster_materials_stock(player, personal)
                .get(&Good::Stone)
                .copied()
                .unwrap_or(0)
                == 0
        {
            return vec![];
        }
        self.visible_board_roads()
            .into_iter()
            .filter_map(|(choice, road)| {
                (!self.state.players[player].unicycle_roads.contains(&road)).then_some(choice)
            })
            .collect()
    }

    pub(crate) fn unicycle_road_observations(&self) -> Vec<UnicycleRoadObservation> {
        if self
            .state
            .players
            .iter()
            .all(|player| player.unicycle_roads.is_empty())
        {
            return vec![];
        }
        let roads = self.visible_board_roads();
        self.state
            .players
            .iter()
            .flat_map(|player| {
                roads
                    .iter()
                    .filter(|(_, road)| player.unicycle_roads.contains(road))
                    .map(|(choice, _)| UnicycleRoadObservation {
                        owner: player.id,
                        road: choice.clone(),
                    })
            })
            .collect()
    }

    pub(crate) fn has_unicycle_road(&self, player: usize, first: &str, second: &str) -> bool {
        let default = GREEN_ACTIONS.map(str::to_owned);
        let green = self.green_action_layout().unwrap_or(&default);
        self.board_road(first, second, green)
            .is_some_and(|road| self.state.players[player].unicycle_roads.contains(&road))
    }

    pub(crate) fn build_unicycle_road(
        &mut self,
        source: &rule_actions::AbilityReceiptSource,
        choice: &RoadChoice,
    ) -> Result<(), RuleError> {
        let player = source.source.user();
        if source.card() != CardId::UnicycleDriver
            || self
                .in_flight_ability_operation(source)
                .is_none_or(|operation| operation.target != "round-start-phase")
            || self.available_fence_pieces(player, None) == 0
        {
            return Err(RuleError::InvalidDecision(
                "Unicycle Driver has no fence available".into(),
            ));
        }
        let cost = unicycle_road_cost();
        let paid = self.state.lifecycle_trace.iter().rev().take_while(|event| event.round == self.state.round).any(|event| {
            event.boundary.is_none() && event.actor == Some(player)
                && event.operation.parent_event_id == Some(source.trigger_event_id)
                && matches!(&event.subject, Some(rounds::LifecycleSubject::AbilityPayment { source: actual, goods })
                    if actual == source && goods == &cost)
                && matches!(&event.result, Some(LifecycleResult::Payment { goods }) if goods == &cost)
        });
        let road = self
            .visible_board_roads()
            .into_iter()
            .find_map(|(candidate, road)| (&candidate == choice).then_some(road));
        if !paid || road.is_none_or(|road| !self.state.players[player].unicycle_roads.insert(road))
        {
            return Err(RuleError::InvalidDecision(
                "Unicycle Driver road payment or location changed".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn musketeer_marker_choices(&self) -> Vec<ImmediateCardOption> {
        let default = GREEN_ACTIONS.map(str::to_owned);
        let green = self.green_action_layout().unwrap_or(&default);
        (1..10)
            .flat_map(|column| (1..6).map(move |row| ActionIntersection { column, row }))
            .filter(|&intersection| {
                intersection_spaces(intersection, &self.round_order, green).is_some()
            })
            .map(|intersection| ImmediateCardOption::MarkIntersection { intersection })
            .collect()
    }

    pub(crate) fn musketeer_occupied_spaces(&self, player: usize) -> Option<u8> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::Musketeer)?
            .physical();
        let intersection = self.state.lifecycle_trace.iter().rev().find_map(|event| {
            if event.boundary.is_some()
                || event.operation.event_id != source.activation_event_id
                || event.actor != Some(source.owner)
            {
                return None;
            }
            match event.result.as_ref()? {
                LifecycleResult::ImmediateCardChoice {
                    source_card: CardId::Musketeer,
                    option: ImmediateCardOption::MarkIntersection { intersection },
                } => Some(*intersection),
                _ => None,
            }
        })?;
        let default = GREEN_ACTIONS.map(str::to_owned);
        let green = self.green_action_layout().unwrap_or(&default);
        let spaces = intersection_spaces(intersection, &self.round_order, green)?;
        let workers = &self.state.players[player].workers;
        let count = spaces
            .iter()
            .filter(|&&space| {
                workers
                    .iter()
                    .any(|location| location.as_deref() == Some(space))
            })
            .count() as u8;
        // Older saves omit this fact for borrowers. It only affects a reward at two or more.
        (player == source.owner || count >= 2).then_some(count)
    }

    pub(crate) fn green_action_layout(&self) -> Option<&[String; 6]> {
        self.state
            .lifecycle_trace
            .iter()
            .find_map(|event| match event.result.as_ref()? {
                LifecycleResult::BoardActionLayout { green_actions, .. }
                    if event.boundary.is_none() =>
                {
                    Some(green_actions)
                }
                _ => None,
            })
    }
    pub(crate) fn queue_green_action_layout(
        &mut self,
        card: CardId,
        event_id: u64,
        owner: usize,
    ) -> Result<(), RuleError> {
        if !matches!(
            card,
            CardId::Waltzer | CardId::Astronomer | CardId::WoodenDraisine
        ) || self.green_action_layout().is_some()
            || self
                .state
                .lifecycle
                .iter()
                .any(|step| matches!(step.effect, LifecycleEffect::ArrangeBoardActions { .. }))
        {
            return Ok(());
        }
        let source = self
            .state
            .card_table
            .successful_plays()
            .find(|play| play.event_id == event_id && play.owner == owner && play.card == card)
            .expect("successful card body");
        let operation = self.operation("card-random-draw", Some(event_id))?;
        self.state.lifecycle.push_front(LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(owner),
            LifecycleEffect::ArrangeBoardActions { source },
        ));
        Ok(())
    }
    pub(crate) fn draw_green_action_layout(
        &mut self,
        source: CardPlayHistory,
    ) -> Result<LifecycleResult, RuleError> {
        let qualified = self
            .state
            .card_table
            .physical_rule_source(source.owner, source.card)
            .filter(|live| live.activation_event_id == source.event_id)
            .ok_or_else(|| RuleError::InvalidDecision("board layout source changed".into()))?;
        if source.card == CardId::Waltzer {
            self.validate_person_pair_source(PersonPairSource::CardRule(RuleSource::Physical {
                source: qualified,
            }))?;
        } else if !matches!(source.card, CardId::Astronomer | CardId::WoodenDraisine) {
            return Err(RuleError::InvalidDecision(
                "invalid board layout source".into(),
            ));
        }
        if self.green_action_layout().is_some() {
            return Err(RuleError::InvalidDecision(
                "board action layout is already fixed".into(),
            ));
        }
        let indices = self.state.card_random.draw_indices(6, 6)?;
        let green_actions =
            std::array::from_fn(|index| GREEN_ACTIONS[indices[index] as usize].to_owned());
        self.undo = None;
        Ok(LifecycleResult::BoardActionLayout {
            source,
            green_actions,
        })
    }
    pub(crate) fn person_pair_origin(&self) -> Option<(usize, PersonPlacementDestination<'_>)> {
        if self.state.lifecycle.is_empty() {
            let pending = self.state.pending.as_ref()?;
            return (pending.stage == Stage::Handoff
                && self.mother_second_destination(pending).is_none()
                && self.draisine_continuation(pending).is_none()
                && pending.completion == PendingCompletion::WorkHandoff)
                .then_some((
                    pending.player,
                    PersonPlacementDestination::ActionSpace(&pending.space),
                ));
        }
        match self.state.lifecycle.front()?.effect {
            LifecycleEffect::EndCardWorkTurn {
                source,
                completion: PendingCompletion::WorkHandoff,
            } => Some((
                source.user(),
                PersonPlacementDestination::Card(source.card()),
            )),
            _ => None,
        }
    }
    pub(crate) fn person_pair_source(
        &self,
        player: usize,
        first: PersonPlacementDestination<'_>,
        second: PersonPlacementDestination<'_>,
    ) -> Option<PersonPairSource> {
        if [first, second].contains(&PersonPlacementDestination::Card(CardId::Chef)) {
            return None;
        }
        let owned = self.state.card_table.rule_cards(player).ok()?;
        let card = cards::person_pair_card(
            &owned,
            first,
            second,
            &self.round_order,
            self.green_action_layout(),
        )
        .filter(|&card| {
            card != CardId::Waltzer
                || [first, second].iter().all(|destination| match destination {
                    PersonPlacementDestination::ActionSpace(id) => {
                        self.state.spaces.iter().any(|space| {
                            space.id == *id
                                && space.source == action_spaces::ActionSpaceSource::Board
                        })
                    }
                    PersonPlacementDestination::Card(_) => false,
                })
        });
        card.and_then(|card| self.state.card_table.rule_source(player, card))
            .or_else(|| self.suffragette_pair_source(player, first, second))
            .map(PersonPairSource::CardRule)
            .or_else(|| {
                self.state
                    .round_context
                    .comic_shop_visits
                    .iter()
                    .rev()
                    .find(|pass| pass.user == player && pass.active(self.state.round))
                    .copied()
                    .map(|comic_shop| PersonPairSource::Visit { comic_shop })
            })
    }
    fn mink_breeder_tolls(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> Vec<occupation_sources::RuleSource> {
        if self.state.round < cards::MINK_BREEDER_FIRST_ROUND {
            return vec![];
        }
        let WorkerRef::Family { index } = worker else {
            return vec![];
        };
        let sources = self
            .state
            .players
            .iter()
            .filter_map(|owner| {
                let source = self
                    .state
                    .card_table
                    .rule_source(owner.id, CardId::MinkBreeder)?;
                (!self.source_used_in_round(source.use_key())).then_some(source)
            })
            .collect::<Vec<_>>();
        if sources.is_empty() {
            return sources;
        }
        let Some((target_board, ..)) = cards::action_space_position(space, &self.round_order, None)
        else {
            return vec![];
        };
        let mut previous = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .filter_map(|entry| {
                if entry.actor != player || entry.stage != Stage::WorkerPlaceBody {
                    return None;
                }
                let WorkerRef::Family { index } = entry.action_use.as_ref()?.placement?.worker
                else {
                    return None;
                };
                Some((index, entry.space.as_str()))
            });
        let Some((first_worker, first_space)) = previous.next() else {
            return vec![];
        };
        if first_worker == index
            || previous.any(|(worker, _)| worker != first_worker)
            || !cards::action_space_position(first_space, &self.round_order, None)
                .is_some_and(|(board, ..)| board == target_board)
            || self
                .state
                .lifecycle_trace
                .iter()
                .rev()
                .take_while(|event| event.round == self.state.round)
                .any(|event| {
                    event.actor == Some(player)
                        && event.boundary.is_none()
                        && matches!(
                            event.result,
                            Some(LifecycleResult::CardWorkerPlacement {
                                person: WorkerIdentity::Family { .. },
                                ..
                            })
                        )
                })
        {
            return vec![];
        }
        sources
    }

    fn qualified_mink_breeder_tolls(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> Result<(Vec<occupation_sources::RuleSource>, u32), RuleError> {
        let sources = self.mink_breeder_tolls(player, worker, space);
        if sources.is_empty() {
            return Ok((sources, 0));
        }
        let outgoing = sources
            .iter()
            .filter(|source| source.user() != player)
            .count() as u32;
        let stock = self.state.players[player]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        if stock < outgoing.max(1) {
            return Err(RuleError::InsufficientGoods);
        }
        Ok((sources, outgoing))
    }

    pub(crate) fn validate_mink_breeder_food(
        &self,
        player: usize,
        worker: WorkerRef,
        space: &str,
    ) -> Result<(), RuleError> {
        self.qualified_mink_breeder_tolls(player, worker, space)
            .map(|_| ())
    }

    pub(crate) fn pay_mink_breeder_toll(&mut self, pending: &Pending) -> Result<(), RuleError> {
        let payer = pending.player;
        let (sources, outgoing) =
            self.qualified_mink_breeder_tolls(payer, pending.worker, &pending.space)?;
        if outgoing > 0 {
            farm_actions::pay_inventory(
                &mut self.state.players[payer].inventory,
                &goods(&[(Good::Food, outgoing)]),
            )?;
        }
        for source in sources {
            let recipient = source.user();
            let goods = goods(&[(Good::Food, 1)]);
            if recipient != payer {
                shared_conversions::checked_receive(
                    &mut self.state.players[recipient].inventory,
                    &goods,
                )?;
            }
            self.record_source_use(source.use_key(), Some(pending.work_turn_event_id))?;
            let operation = self.operation("goods-transfer", Some(pending.worker_event_id))?;
            self.state.lifecycle_trace.push(LifecycleEvent {
                action_cause: pending.action_cause(),
                operation,
                boundary: None,
                round: self.state.round,
                actor: Some(payer),
                subject: Some(rounds::LifecycleSubject::PlacementFoodToll {
                    source,
                    goods: goods.clone(),
                }),
                result: Some(LifecycleResult::PlayerTransfer { recipient, goods }),
            });
        }
        Ok(())
    }

    fn suffragette_pair_source(
        &self,
        player: usize,
        first: PersonPlacementDestination<'_>,
        second: PersonPlacementDestination<'_>,
    ) -> Option<crate::occupation_sources::RuleSource> {
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::Suffragette)?;
        let pending = self
            .state
            .pending
            .as_ref()
            .filter(|pending| pending.player == player)?;
        if self.has_placed_person_before_action(player, Some(pending.work_turn_event_id)) {
            return None;
        }
        let (
            PersonPlacementDestination::ActionSpace(first),
            PersonPlacementDestination::ActionSpace(second),
        ) = (first, second)
        else {
            return None;
        };
        let board = |id| {
            self.state
                .spaces
                .iter()
                .any(|space| {
                    space.id == id && space.source == action_spaces::ActionSpaceSource::Board
                })
                .then(|| cards::action_space_board(id, &self.round_order))
                .flatten()
        };
        if board(first)? == board(second)? {
            return None;
        }
        let fee = self
            .action_space_fee(player, second)
            .ok()?
            .map_or(0, |fee| fee.goods.get(&Good::Food).copied().unwrap_or(0));
        let food = Self::suffragette_food_cost().checked_add(fee)?;
        self.action_food_ability_payment_available(player, &goods(&[(Good::Food, food)]))
            .then_some(source)
    }

    fn suffragette_food_cost() -> u32 {
        cards::card(CardId::Suffragette)
            .expect("Suffragette definition")
            .modifiers
            .into_iter()
            .find_map(|modifier| match modifier {
                cards::Modifier::FirstTurnDifferentBoardPair { food_cost } => Some(food_cost),
                _ => None,
            })
            .expect("Suffragette pair cost")
    }

    pub(crate) fn queue_suffragette_pair_payment(
        &mut self,
        source: PersonPairSource,
    ) -> Result<(), RuleError> {
        let PersonPairSource::CardRule(source) = source else {
            return Ok(());
        };
        if source.card() != CardId::Suffragette {
            return Ok(());
        }
        let placement = self
            .state
            .pending
            .as_ref()
            .expect("board pair placement")
            .worker_event_id;
        let operation = self.operation("goods-pay", Some(placement))?;
        let mut steps = VecDeque::new();
        Self::queue_operation(
            &mut steps,
            Phase::Work,
            self.state.round,
            &operation,
            Some(source.user()),
            LifecycleEffect::PaySuffragettePair { source, placement },
        );
        for step in &mut steps {
            step.event.subject = Some(LifecycleSubject::SuffragettePairPayment { source });
        }
        self.state.lifecycle.append(&mut steps);
        Ok(())
    }

    pub(crate) fn pay_suffragette_pair(
        &mut self,
        source: crate::occupation_sources::RuleSource,
        placement: u64,
    ) -> Result<Inventory, RuleError> {
        let pair_source = PersonPairSource::CardRule(source);
        self.validate_person_pair_source(pair_source)?;
        let valid = self.state.pending.as_ref().is_some_and(|pending| {
            pending.player == source.user() && pending.worker_event_id == placement
                && pending.stage == Stage::WorkerPlaceBefore
                && matches!(pending.completion, PendingCompletion::PersonPairSecond { source: pair, .. } if pair == pair_source)
        });
        if source.card() != CardId::Suffragette || !valid {
            return Err(RuleError::InvalidDecision(
                "invalid consecutive placement payment".into(),
            ));
        }
        let cost = goods(&[(Good::Food, Self::suffragette_food_cost())]);
        farm_actions::pay_inventory(&mut self.state.players[source.user()].inventory, &cost)?;
        Ok(cost)
    }

    pub(crate) fn suffragette_pair_has_paid(
        &self,
        source: PersonPairSource,
        placement: u64,
    ) -> bool {
        let PersonPairSource::CardRule(source) = source else {
            return true;
        };
        source.card() != CardId::Suffragette || self.state.lifecycle_trace.iter().rev()
            .take_while(|event| event.round == self.state.round).any(|event| {
                event.operation.parent_event_id == Some(placement) && event.boundary.is_none()
                    && event.subject == Some(LifecycleSubject::SuffragettePairPayment { source })
                    && matches!(&event.result, Some(LifecycleResult::Payment { goods }) if goods.get(&Good::Food) == Some(&Self::suffragette_food_cost()))
            })
    }
    pub(crate) fn person_pair_first_turn(&self) -> Option<u64> {
        self.state
            .pending
            .as_ref()
            .map(|pending| pending.work_turn_event_id)
            .or_else(|| {
                self.state
                    .lifecycle
                    .front()
                    .map(|step| step.event.operation.event_id)
            })
    }

    pub(crate) fn obedient_brother_source(
        &self,
        player: usize,
        worker: WorkerRef,
        first_turn: u64,
    ) -> Option<crate::occupation_sources::RuleSource> {
        let WorkerRef::Family { index } = worker else {
            return None;
        };
        if self.state.players[player].workers.len() != 4 {
            return None;
        }
        let source = self
            .state
            .card_table
            .rule_source(player, CardId::ObedientBrother)?;
        let board_placements = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .filter_map(|entry| {
                if entry.actor != player || entry.stage != Stage::WorkerPlaceBody {
                    return None;
                }
                let WorkerRef::Family { index } = entry.action_use.as_ref()?.placement?.worker
                else {
                    return None;
                };
                Some((index, entry.work_turn.event_id))
            });
        let card_placements = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
            .filter_map(|event| {
                if event.actor != Some(player) || event.boundary.is_some() {
                    return None;
                }
                let LifecycleResult::CardWorkerPlacement {
                    person: WorkerIdentity::Family { index },
                    ..
                } = event.result.as_ref()?
                else {
                    return None;
                };
                Some((*index, event.operation.parent_event_id?))
            });
        let mut first_placements = std::collections::BTreeMap::new();
        for (person, turn) in board_placements.chain(card_placements) {
            if turn <= first_turn {
                first_placements
                    .entry(person)
                    .and_modify(|existing: &mut u64| *existing = (*existing).min(turn))
                    .or_insert(turn);
            }
        }
        (first_placements.len() == 3
            && first_placements.values().any(|&turn| turn == first_turn)
            && !first_placements.contains_key(&index))
        .then_some(source)
    }

    pub(crate) fn placement_permission_after_pair_origin(
        &self,
        player: usize,
        worker: WorkerRef,
        destination: &str,
        first_turn: Option<u64>,
    ) -> Result<Option<crate::stored_goods::PlacementPermission>, RuleError> {
        let ordinary = self.placement_permission(player, worker, destination);
        let Some(first_turn) =
            first_turn.filter(|_| matches!(ordinary, Err(RuleError::OccupiedSpace(_))))
        else {
            return ordinary;
        };
        let Some(source) = self.obedient_brother_source(player, worker, first_turn) else {
            return ordinary;
        };
        let used_same_space = self.state.trace[self.state.round_context.work_trace_start..]
            .iter()
            .any(|entry| {
                entry.actor == player
                    && entry.stage == Stage::WorkerPlaceBody
                    && entry.work_turn.event_id == first_turn
                    && entry.space == destination
            });
        if used_same_space
            && self.state.spaces.iter().any(|space| {
                space.id == destination
                    && (space.refill.is_empty()
                        || !space.accumulation.is_empty()
                        || !space.immediate.is_empty()
                        || destination == "p5_build_room_or_traveling_players"
                        || self.marked_space_bake_available(player, destination))
            })
        {
            Ok(Some(
                crate::stored_goods::PlacementPermission::SourceAccess(source),
            ))
        } else {
            ordinary
        }
    }

    pub(crate) fn validate_person_pair_source(
        &self,
        source: PersonPairSource,
    ) -> Result<(), RuleError> {
        let live = match source {
            PersonPairSource::CardRule(source) => self.state.card_table.rule_source_live(source),
            PersonPairSource::Visit { comic_shop } => {
                comic_shop.active(self.state.round)
                    && self
                        .state
                        .round_context
                        .comic_shop_visits
                        .contains(&comic_shop)
            }
        };
        if !live {
            return Err(RuleError::InvalidDecision(
                "person pair source is no longer active".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn godfather_uses_occupied_growth_round_cards_across_board_seams() {
        let mut rounds = [
            "sow_and_bake",
            "sheep",
            "major_or_minor",
            "fences",
            "family_growth_then_minor",
            "stone_1",
            "renovate_then_improvement",
            "vegetable",
            "wild_boar",
            "cattle",
            "stone_2",
            "family_growth_without_room",
            "plow_and_sow",
            "renovate_then_fences",
        ]
        .map(str::to_owned);

        assert!(adjacent_to_occupied_family_growth(
            "vegetable",
            &["family_growth_then_minor"],
            &rounds,
            None,
        ));
        assert!(adjacent_to_occupied_family_growth(
            "renovate_then_fences",
            &["family_growth_without_room"],
            &rounds,
            None,
        ));
        assert!(!adjacent_to_occupied_family_growth(
            "major_or_minor",
            &["family_growth_then_minor"],
            &rounds,
            None,
        ));
        assert!(!adjacent_to_occupied_family_growth(
            "vegetable",
            &[],
            &rounds,
            None,
        ));
        let green = GREEN_ACTIONS.map(str::to_owned);
        assert!(!adjacent_to_occupied_family_growth(
            "p5_take_animals",
            &["p5_occupation_or_family_growth"],
            &rounds,
            Some(&green),
        ));

        rounds.swap(4, 7);
        assert!(adjacent_to_occupied_family_growth(
            "vegetable",
            &["family_growth_then_minor"],
            &rounds,
            None,
        ));
    }

    #[test]
    fn o_waltzer_printed_geometry_excludes_diagonal_and_cross_board_spaces() {
        let green = GREEN_ACTIONS.map(str::to_owned);
        assert!(adjacent_on_same_board(
            &green[0],
            &green[1],
            &[],
            Some(&green)
        ));
        assert!(adjacent_on_same_board(
            &green[1],
            &green[3],
            &[],
            Some(&green)
        ));
        assert!(adjacent_on_same_board(
            &green[1],
            "starting_player",
            &[],
            Some(&green)
        ));
        assert!(!adjacent_on_same_board(
            &green[0],
            &green[3],
            &[],
            Some(&green)
        ));
        assert!(!adjacent_on_same_board(
            &green[0],
            "starting_player",
            &[],
            Some(&green)
        ));
        assert!(!adjacent_on_same_board(
            "grain_seeds",
            "forest",
            &[],
            Some(&green)
        ));
        assert!(!adjacent_on_same_board(
            "coffee_house",
            &green[1],
            &[],
            Some(&green)
        ));
    }
}
