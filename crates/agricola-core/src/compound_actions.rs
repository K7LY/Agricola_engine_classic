//! Ordinary compound action branches share one placement and action-use event.
use super::*;
use crate::farm::FarmPlan;

/// A typed branch that actually completed inside one action use. Selectors read
/// this immutable result instead of inferring a choice from the shared space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionBranch {
    BuildRoom,
    BuildStable,
    BuildFences,
    TravelingPlayers,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionUseFact {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starting_player_claim_deferred: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bobbin_table_lifecycle_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fish_pond_food: Option<std::num::NonZeroU32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub round_stock_matches: Vec<occupation_sources::PhysicalRuleSource>,
    /// Successful regular placement, captured before its action effects.
    pub placement: Option<WorkerPlacementFact>,
    /// A person already on the action space whose action is resolving now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_worker: Option<WorkerRef>,
    pub movement: Option<crate::work_movements::WorkerMovementFact>,
    pub completed_branches: Vec<ActionBranch>,
    pub taken: Inventory,
    pub received: Inventory,
    /// Effective owner benefit after ActionUse.Before; the space remains physical.
    pub additional_space_owner_rule: Option<crate::occupation_sources::RuleSource>,
    pub card_space_bonus: Option<crate::action_spaces::CardActionSpaceBonus>,
    pub card_space_visit: Option<crate::action_spaces::CardActionSpaceVisit>,
}
/// Placement evidence remains fixed even if subsequent effects add people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerPlacementFact {
    pub worker: WorkerRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_placement_ordinal: Option<std::num::NonZeroU32>,
    pub last_person: bool,
}

impl Game {
    pub(crate) fn action_round_stock_matches(
        &self,
        player: usize,
        space: &str,
    ) -> Vec<occupation_sources::PhysicalRuleSource> {
        let Some(round) = self.scheduled_space_round(space) else {
            return vec![];
        };
        let inventory = &self.state.players[player].inventory;
        [
            (CardId::ClutchDrive, Good::Wood),
            (CardId::HoveringStone, Good::Stone),
        ]
        .into_iter()
        .filter_map(|(card, good)| {
            // This snapshot precedes the action's payout or other live stock changes.
            (inventory.get(&good) == Some(&u32::from(round)))
                .then(|| self.state.card_table.physical_rule_source(player, card))
                .flatten()
        })
        .collect()
    }
}

impl ActionUseFact {
    pub(crate) fn complete(&mut self, branch: ActionBranch) {
        if !self.completed_branches.contains(&branch) {
            self.completed_branches.push(branch);
        }
    }
}

/// Progress belongs only to branches the chosen action actually offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionProgress {
    Single,
    MinorAfterMain {
        completed: bool,
    },
    SowAndBake {
        sown: bool,
        baked: bool,
    },
    PlowAndSow {
        plowed: bool,
        sown: bool,
    },
    RenovateThenImprovement {
        renovated: bool,
    },
    RenovateOrBuildThenStables {
        main_completed: bool,
        built_stables: bool,
    },
    RenovateThenFences {
        renovated: bool,
        fenced: bool,
    },
}
impl ActionProgress {
    pub(crate) fn initial(space: &str) -> Self {
        match space {
            "starting_player" | "family_growth_then_minor" => {
                Self::MinorAfterMain { completed: false }
            }
            "sow_and_bake" => Self::SowAndBake {
                sown: false,
                baked: false,
            },
            "plow_and_sow" => Self::PlowAndSow {
                plowed: false,
                sown: false,
            },
            "renovate_then_improvement" => Self::RenovateThenImprovement { renovated: false },
            "renovate_then_fences" => Self::RenovateThenFences {
                renovated: false,
                fenced: false,
            },
            _ => Self::Single,
        }
    }
    pub(crate) fn allows_farm(&self, plan: &FarmPlan) -> bool {
        match (self, plan) {
            (Self::Single, _) => true,
            (
                Self::RenovateOrBuildThenStables {
                    main_completed,
                    built_stables,
                },
                FarmPlan::Build { rooms, stables },
            ) => (rooms.is_empty() || !*main_completed) && (stables.is_empty() || !*built_stables),
            (
                Self::RenovateOrBuildThenStables { main_completed, .. },
                FarmPlan::Renovate { .. },
            ) => !*main_completed,
            (
                Self::RenovateThenImprovement { renovated }
                | Self::RenovateThenFences { renovated, .. },
                FarmPlan::Build { rooms, stables },
            ) => !*renovated && !rooms.is_empty() && stables.is_empty(),
            (
                Self::SowAndBake { sown, .. },
                FarmPlan::Sow { .. }
                | FarmPlan::SowWithSmallholder { .. }
                | FarmPlan::SowWithScarecrow { .. },
            ) => !*sown,
            (Self::PlowAndSow { plowed, .. }, FarmPlan::Plow { .. }) => !*plowed,
            (
                Self::PlowAndSow { sown, .. },
                FarmPlan::Sow { .. }
                | FarmPlan::SowWithSmallholder { .. }
                | FarmPlan::SowWithScarecrow { .. },
            ) => !*sown,
            (
                Self::RenovateThenImprovement { renovated }
                | Self::RenovateThenFences { renovated, .. },
                FarmPlan::Renovate { .. },
            ) => !*renovated,
            (Self::RenovateThenFences { renovated, fenced }, FarmPlan::Fence { .. }) => {
                *renovated && !*fenced
            }
            _ => false,
        }
    }
    pub(crate) fn complete_farm(&mut self, plan: &FarmPlan) {
        match (self, plan) {
            (
                Self::RenovateOrBuildThenStables {
                    main_completed,
                    built_stables,
                },
                FarmPlan::Build { rooms, stables },
            ) => {
                *main_completed |= !rooms.is_empty();
                *built_stables |= !stables.is_empty();
            }
            (
                Self::RenovateOrBuildThenStables { main_completed, .. },
                FarmPlan::Renovate { .. },
            ) => {
                *main_completed = true;
            }
            (
                Self::RenovateThenImprovement { renovated }
                | Self::RenovateThenFences { renovated, .. },
                FarmPlan::Build { rooms, .. },
            ) if !rooms.is_empty() => *renovated = true,
            (
                Self::SowAndBake { sown, .. } | Self::PlowAndSow { sown, .. },
                FarmPlan::Sow { .. }
                | FarmPlan::SowWithSmallholder { .. }
                | FarmPlan::SowWithScarecrow { .. },
            ) => *sown = true,
            (Self::PlowAndSow { plowed, .. }, FarmPlan::Plow { .. }) => *plowed = true,
            (
                Self::RenovateThenImprovement { renovated }
                | Self::RenovateThenFences { renovated, .. },
                FarmPlan::Renovate { .. },
            ) => *renovated = true,
            (Self::RenovateThenFences { fenced, .. }, FarmPlan::Fence { .. }) => *fenced = true,
            _ => {}
        }
    }
    pub(crate) fn complete_main(&mut self) {
        if let Self::MinorAfterMain { completed } = self {
            *completed = true;
        }
    }
    pub(crate) fn may_minor(&self) -> bool {
        matches!(self, Self::MinorAfterMain { completed: true })
    }
    pub(crate) fn may_bake(&self) -> bool {
        matches!(self, Self::SowAndBake { baked: false, .. })
    }
    pub(crate) fn complete_bake(&mut self) {
        if let Self::SowAndBake { baked, .. } = self {
            *baked = true;
        }
    }
    pub(crate) fn may_improve(&self) -> bool {
        matches!(self, Self::RenovateThenImprovement { renovated: true })
    }
    fn may_finish(&self) -> bool {
        match self {
            Self::SowAndBake { sown, baked } => *sown || *baked,
            Self::RenovateOrBuildThenStables {
                main_completed,
                built_stables,
            } => *main_completed || *built_stables,
            Self::PlowAndSow { plowed, sown } => *plowed || *sown,
            Self::RenovateThenImprovement { renovated }
            | Self::RenovateThenFences { renovated, .. } => *renovated,
            Self::Single => false,
            Self::MinorAfterMain { completed } => *completed,
        }
    }
    pub(crate) fn farm_continuation(&self) -> Stage {
        match self {
            Self::Single
            | Self::RenovateThenFences { fenced: true, .. }
            | Self::RenovateOrBuildThenStables {
                main_completed: true,
                built_stables: true,
            } => Stage::ActionUseAfter,
            _ => Stage::ActionChoice,
        }
    }
}
impl Game {
    pub(crate) fn compound_space(space: &str) -> bool {
        matches!(
            space,
            "starting_player"
                | "family_growth_then_minor"
                | "sow_and_bake"
                | "plow_and_sow"
                | "renovate_then_improvement"
                | "renovate_then_fences"
                | "p5_build_room_or_traveling_players"
        )
    }
    pub(crate) fn glasses_maker_active(&self, player: usize) -> bool {
        self.state
            .card_table
            .rule_source(player, CardId::GlassesMaker)
            .is_some()
    }
    pub(crate) fn initial_action_progress(&self, player: usize, space: &str) -> ActionProgress {
        if space == "build_rooms_or_stables" && self.glasses_maker_active(player) {
            ActionProgress::RenovateOrBuildThenStables {
                main_completed: false,
                built_stables: false,
            }
        } else {
            ActionProgress::initial(space)
        }
    }
    fn traveling_goods(&self) -> Inventory {
        self.state
            .spaces
            .iter()
            .find(|s| s.id == "p5_build_room_or_traveling_players")
            .expect("five-player space")
            .accumulation
            .clone()
    }
    pub(crate) fn has_farm_action(&self, player: usize, space: &str) -> bool {
        self.has_printed_farm_action(player, space)
            || self.thresher_unlocks_farm_action(player, space)
    }
    pub(crate) fn has_printed_farm_action(&self, player: usize, space: &str) -> bool {
        if space == "p5_build_room_or_traveling_players" && !self.traveling_goods().is_empty() {
            return true;
        }
        let actor = &self.state.players[player];
        let stock = self.fraudster_materials_stock(player, &actor.inventory);
        self.has_payable_simple_farm_plan(player, space, &stock)
            || self.sparren_castle_funds_renovation(player, space)
            || (matches!(space, "sow_and_bake" | "plow_and_sow")
                && self.has_legal_sow_plan(player, &stock, None))
            || (space == "fences"
                && self.has_player_fence_plan(
                    player,
                    self.fence_piece_budget(player, &stock, None, self.farm_work_turn()),
                ))
            || (space == "sow_and_bake"
                && (!self.begin_bake_candidates(player).is_empty()
                    || self.can_store_kitchen_food(player)))
            || self
                .next_visitor_projection(player, space)
                .is_some_and(|projected| projected.has_farm_action(player, space))
    }
    pub(crate) fn has_payable_simple_farm_plan(
        &self,
        player: usize,
        space: &str,
        stock: &Inventory,
    ) -> bool {
        let farm = &self.state.players[player].farm;
        let progress = self.initial_action_progress(player, space);
        self.simple_farm_plans(player)
            .into_iter()
            .filter(|plan| {
                self.farm_plan_matches(player, space, plan) && progress.allows_farm(plan)
            })
            .any(|plan| {
                self.printed_farm_cost_choices(player, farm, plan, space)
                    .iter()
                    .any(|choice| self.farm_choice_affordable(player, stock, choice, None))
            })
    }

    fn thresher_unlocks_farm_action(&self, player: usize, space: &str) -> bool {
        if !matches!(space, "sow_and_bake" | "plow_and_sow")
            || self
                .state
                .card_table
                .rule_source(player, CardId::Thresher)
                .is_none()
        {
            return false;
        }
        let mut stock = self.state.players[player].inventory.clone();
        if farm_actions::pay_inventory(&mut stock, &goods(&[(Good::Food, 1)])).is_err() {
            return false;
        }
        let grain = stock.entry(Good::Grain).or_default();
        let Some(total) = grain.checked_add(1) else {
            return false;
        };
        *grain = total;
        if self.has_legal_sow_plan(player, &stock, None) {
            return true;
        }
        if space == "sow_and_bake" {
            let mut projected = self.clone();
            projected.state.players[player].inventory = stock;
            !projected.begin_bake_candidates(player).is_empty()
        } else {
            false
        }
    }
    pub(crate) fn compound_choices(&self, player: usize) -> Vec<Command> {
        let pending = self.state.pending.as_ref().expect("compound choice");
        let mut actions = vec![];
        if pending.space == "p5_build_room_or_traveling_players"
            && !self.traveling_goods().is_empty()
        {
            actions.push(Command::ChooseTravelingPlayers { player });
        }
        actions.extend(
            self.farm_choices(player, &pending.space)
                .into_iter()
                .map(|choice| Command::ChooseFarm {
                    decline_hedge_keeper: choice.decline_hedge_keeper,
                    construction_payment: choice.construction_payment,
                    wood_substitution: choice.wood_substitution,
                    wood_carver: choice.wood_carver,
                    renovation_cost: choice.renovation_cost,
                    player,
                    plan: choice.plan,
                    room_costs: choice.room_costs,
                }),
        );
        if pending.progress.may_bake() {
            actions.extend(self.begin_bake_candidates(player));
            if self.can_store_kitchen_food(player) {
                actions.push(Self::kitchen_storage_choice(player));
            }
        }
        if pending.progress.may_improve() || pending.progress.may_minor() {
            actions.extend(self.card_choices(player));
        }
        if pending.progress.may_finish() {
            actions.push(Command::FinishAction { player });
        }
        actions
    }
    pub(crate) fn can_offer_lovers_tryst(&self, pending: &Pending) -> bool {
        let card = CardId::LoversTryst;
        let player = pending.player;
        self.state.card_table.hand(player).is_ok_and(|hand| hand.contains(&card))
            && self.vacant_family_rooms(player) != 0
            && !self.growth_destinations_with_room_quota(
                player,
                self.acting_worker_for_pending(player, pending),
                cards::FamilyGrowthRoomRule::Ordinary,
                1,
                1,
                false,
            ).is_empty()
            && !self.state.trace.iter().any(|event| {
                event.actor == player && event.stage == Stage::FamilyGrowBody
                    && event.family.as_ref().is_some_and(|growth| matches!(
                        growth.origin, crate::rounds::FamilyGrowthOrigin::CardEffect { source } if source == card
                    ))
            })
            && !self.card_choices_for_card(player, &pending.space, None, card).is_empty()
    }

    pub(crate) fn claim_deferred_starting_player(&mut self, pending: &mut Pending) {
        if std::mem::take(&mut pending.action_use.starting_player_claim_deferred) {
            self.state.starting_player = pending.player;
        }
    }

    pub(crate) fn finish_action(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        let may_finish_grant = self.state.pending.as_ref().is_some_and(|pending| {
            self.immediate_granted_action_may_finish(pending)
                || self.sunday_lessons_may_finish(pending)
                || matches!(
                    pending
                        .granted_action
                        .as_ref()
                        .map(cards::GrantedAction::base_action),
                    Some(cards::GrantedAction::AdditionalImprovementSequence { index, .. }) if pending.space == "card_grant" || *index > 0
                )
        });
        let pending = self
            .state
            .pending
            .as_mut()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player {
            return Err(RuleError::WrongPlayer {
                expected: pending.player,
                actual: player,
            });
        }
        if pending.stage != Stage::ActionChoice
            || (!pending.progress.may_finish() && !may_finish_grant)
        {
            return Err(RuleError::InvalidDecision(
                "action requires its mandatory branch or at least one and/or branch".into(),
            ));
        }
        pending.stage = if matches!(
            pending.completion,
            PendingCompletion::ImmediateCardEffect { .. }
        ) {
            Stage::Handoff
        } else {
            Stage::ActionUseAfter
        };
        self.admit_merchant_after_original_decline(player)?;
        let mut pending = self.state.pending.take().expect("validated parent action");
        if pending.stage == Stage::ActionUseAfter {
            self.claim_deferred_starting_player(&mut pending);
            self.queue_marked_action_bake(&mut pending)?;
        }
        self.state.pending = Some(pending);
        self.refresh_lifecycle_state();
        Ok(())
    }
    pub(crate) fn choose_traveling_players(&mut self, player: usize) -> Result<(), RuleError> {
        check_player(player)?;
        if !self.state.lifecycle.is_empty() {
            return Err(RuleError::ResolutionPending);
        }
        let mut pending = self
            .state
            .pending
            .take()
            .ok_or(RuleError::NoResolutionPending)?;
        if pending.player != player {
            return Err(RuleError::WrongPlayer {
                expected: pending.player,
                actual: player,
            });
        }
        if pending.space != "p5_build_room_or_traveling_players"
            || pending.stage != Stage::ActionChoice
        {
            return Err(RuleError::InvalidDecision(
                "traveling players requires its unselected five-player action".into(),
            ));
        }
        let inventory = self.traveling_goods();
        self.prepare_traveling_players_take(&mut pending, inventory)?;
        pending.stage = Stage::GoodsTakeBefore;
        self.state.pending = Some(pending);
        Ok(())
    }

    pub(crate) fn prepare_traveling_players_take(
        &mut self,
        pending: &mut Pending,
        inventory: Inventory,
    ) -> Result<(), RuleError> {
        if inventory.is_empty() {
            return Err(RuleError::NoLegalAction(pending.space.clone()));
        }
        let take_event_id = self.allocate_id()?;
        pending.take_event_id = Some(take_event_id);
        pending.bundles = vec![GoodsFact {
            bundle_id: self.allocate_id()?,
            goods: inventory,
            from: GoodsSource::ActionSpace {
                space: pending.space.clone(),
            },
            cause: ActionCause {
                event_id: pending.action_event_id,
                space: pending.space.clone(),
            },
            take_event_id,
            receive_event_id: self.allocate_id()?,
            base: true,
        }];
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card_table::CardTable;
    use crate::farm::{CellId, Crop, HouseMaterial, Planting};
    fn cell(n: u8) -> CellId {
        CellId::try_from(n).unwrap()
    }
    fn fixture(space: &str, stock: Inventory) -> Game {
        let mut game = Game::new(9137, 0).unwrap();
        crate::schedule_round_space_for_test(&mut game, space);
        if !game.state.spaces.iter().any(|s| s.id == space) {
            game.state.spaces.push(round_space(space));
        }
        game.state.round = game.scheduled_space_round(space).unwrap_or(1);
        game.state.players[0].inventory = stock;
        game
    }
    fn activate_conjurer(game: &mut Game) {
        game.state.card_table =
            CardTable::new([vec![CardId::Conjurer], vec![], vec![], vec![], vec![]]).unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Conjurer,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                game.state.round,
            )
            .unwrap();
        let event_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, event_id)
            .unwrap();
    }
    fn activate_occupation(game: &mut Game, owner: usize, card: CardId) {
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == owner { vec![card] } else { vec![] }
        }))
        .unwrap();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                Some(0),
                game.state.round,
            )
            .unwrap();
        let event_id = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, event_id)
            .unwrap();
    }
    fn apply(game: &mut Game, command: Command) {
        let id = format!("compound-{}", game.ledger.len());
        game.apply(&id, command).unwrap();
    }
    fn settle(game: &mut Game) {
        for _ in 0..100 {
            if game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_none_or(|p| p.stage == Stage::ActionChoice)
            {
                return;
            }
            if game
                .lifecycle_observation()
                .is_some_and(|o| o.requires_choice)
            {
                return;
            }
            apply(game, Command::Advance);
        }
        panic!("compound action did not reach a finite choice");
    }
    fn start(game: &mut Game, space: &str) {
        apply(
            game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        settle(game);
    }
    fn choose_farm(game: &mut Game, plan: FarmPlan) {
        apply(
            game,
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: match &plan {
                    crate::farm::FarmPlan::Build { rooms, .. } => {
                        vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                    }
                    _ => vec![],
                },
                player: 0,
                plan,
            },
        );
        settle(game);
    }
    fn sow_at(n: u8) -> FarmPlan {
        FarmPlan::Sow {
            plantings: vec![Planting {
                site: (cell(n)).into(),
                crop: Crop::Grain,
            }],
        }
    }
    fn reject(game: &mut Game, command: Command) {
        let before = game.clone();
        assert!(game.apply("rejected", command).is_err());
        assert_eq!(*game, before);
    }
    #[test]
    fn five_player_room_branch_builds_exactly_one_room_and_leaves_all_accumulated_food() {
        let space = "p5_build_room_or_traveling_players";
        let mut game = fixture(
            space,
            goods(&[(Good::Wood, 12), (Good::Reed, 4), (Good::Food, 2)]),
        );
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == space)
            .unwrap()
            .accumulation = goods(&[(Good::Food, 4)]);
        let before = game.state.clone();
        start(&mut game, space);
        assert!(game.state.pending.as_ref().unwrap().bundles.is_empty());
        assert!(game.state.pending.as_ref().unwrap().take_event_id.is_none());
        for plan in [
            FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(2)],
            },
            FarmPlan::Build {
                rooms: vec![cell(2), cell(3)],
                stables: vec![],
            },
            FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![cell(3)],
            },
        ] {
            reject(
                &mut game,
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    room_costs: match &plan {
                        crate::farm::FarmPlan::Build { rooms, .. } => {
                            vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                        }
                        _ => vec![],
                    },
                    player: 0,
                    plan,
                },
            );
        }
        choose_farm(
            &mut game,
            FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![],
            },
        );
        assert!(game.state.pending.is_none());
        assert_eq!(game.state.players[0].farm.room_count(), 3);
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 7);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
        assert_eq!(game.traveling_goods(), goods(&[(Good::Food, 4)]));
        assert!(!game.state.trace.iter().any(|e| {
            e.operation
                .as_ref()
                .is_some_and(|op| matches!(op.target.as_str(), "goods-take" | "goods-receive"))
        }));
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
        start(&mut game, space);
        apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
        settle(&mut game);
        assert_eq!(game.state.players[0].farm.room_count(), 2);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
        assert!(game.traveling_goods().is_empty());
        let after_receipts: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|e| {
                e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "goods-receive")
                    && e.boundary == Some(Boundary::After)
            })
            .collect();
        assert_eq!(after_receipts.len(), 1);
        let fact = after_receipts[0].goods.first().unwrap();
        assert_eq!(fact.goods, goods(&[(Good::Food, 4)]));
        assert_eq!(
            fact.from,
            GoodsSource::ActionSpace {
                space: space.into()
            }
        );
    }
    #[test]
    fn conjurer_reads_the_completed_five_player_branch_from_the_action_result() {
        let space = "p5_build_room_or_traveling_players";

        let mut room = fixture(
            space,
            goods(&[(Good::Wood, 12), (Good::Reed, 4), (Good::Food, 2)]),
        );
        activate_conjurer(&mut room);
        start(&mut room, space);
        choose_farm(
            &mut room,
            FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![],
            },
        );
        assert!(room.timing_observation().is_none());
        let room_after = room
            .state
            .trace
            .iter()
            .find(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "action-use")
            })
            .unwrap();
        assert_eq!(
            room_after.action_use.as_ref().unwrap().completed_branches,
            [ActionBranch::BuildRoom]
        );

        let mut traveling = fixture(space, goods(&[(Good::Food, 2)]));
        activate_conjurer(&mut traveling);
        traveling
            .state
            .spaces
            .iter_mut()
            .find(|action| action.id == space)
            .unwrap()
            .accumulation = goods(&[(Good::Food, 4)]);
        start(&mut traveling, space);
        apply(
            &mut traveling,
            Command::ChooseTravelingPlayers { player: 0 },
        );
        settle(&mut traveling);

        let timing = traveling.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "action-use");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::Conjurer);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Grain, 1)])
            }
        );
        let saved = serde_json::to_string(&traveling).unwrap();
        let mut traveling = serde_json::from_str::<Game>(&saved).unwrap();
        assert_eq!(traveling.timing_observation().unwrap(), timing);

        apply(
            &mut traveling,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        settle(&mut traveling);
        assert_eq!(traveling.state.players[0].inventory[&Good::Food], 6);
        assert_eq!(traveling.state.players[0].inventory[&Good::Grain], 1);
        let traveling_after = traveling
            .state
            .trace
            .iter()
            .find(|event| {
                event.boundary == Some(Boundary::After)
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "action-use")
            })
            .unwrap();
        assert_eq!(
            traveling_after
                .action_use
                .as_ref()
                .unwrap()
                .completed_branches,
            [ActionBranch::TravelingPlayers]
        );
    }
    #[test]
    fn street_musician_reacts_to_another_players_completed_traveling_branch() {
        let space = "p5_build_room_or_traveling_players";
        let mut game = fixture(space, goods(&[(Good::Food, 2)]));
        activate_occupation(&mut game, 1, CardId::StreetMusician);
        game.state
            .spaces
            .iter_mut()
            .find(|action| action.id == space)
            .unwrap()
            .accumulation = goods(&[(Good::Food, 4)]);

        start(&mut game, space);
        apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
        settle(&mut game);

        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.player, 1);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::StreetMusician);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Grain, 1)])
            }
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: timing.choices[0].key,
            },
        );
        settle(&mut game);
        assert_eq!(game.state.players[1].inventory[&Good::Grain], 1);
    }
    #[test]
    fn another_players_sowing_opens_the_field_worker_reaction() {
        let mut game = fixture("sow_and_bake", goods(&[(Good::Grain, 1)]));
        activate_occupation(&mut game, 1, CardId::FieldWorker);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell(2)],
            })
            .unwrap()
            .0;
        let food_before = game.state.players[1].inventory[&Good::Food];

        start(&mut game, "sow_and_bake");
        choose_farm(&mut game, sow_at(2));
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "crop-sow");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.player, 1);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::FieldWorker);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: timing.choices[0].key,
            },
        );
        settle(&mut game);
        apply(&mut game, Command::FinishAction { player: 0 });
        settle(&mut game);
        assert_eq!(
            game.state.players[1].inventory[&Good::Food],
            food_before + 1
        );
    }
    #[test]
    fn clear_cutting_receives_from_completed_game_field_plow_fact() {
        let mut game = fixture("plow_field", goods(&[(Good::Wood, 1)]));
        game.state.card_table = CardTable::new([
            vec![CardId::ApplePicker, CardId::ClearCutting],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for (card, occupation_fee) in [(CardId::ApplePicker, Some(0)), (CardId::ClearCutting, None)]
        {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    occupation_fee,
                    game.state.round,
                )
                .unwrap();
            let event_id = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, event_id)
                .unwrap();
        }
        let wood_before = game.state.players[0].inventory[&Good::Wood];

        start(&mut game, "plow_field");
        choose_farm(
            &mut game,
            FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell(2)],
            },
        );
        let timing = game.timing_observation().expect("field plow timing");
        assert_eq!(timing.operation.target, "field-plow");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::ClearCutting);
        assert_eq!(
            timing.choices[0].effect,
            crate::TimingEffect::Receive {
                goods: goods(&[(Good::Wood, 1)]),
            }
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: timing.choices[0].key,
            },
        );
        settle(&mut game);
        assert_eq!(
            game.state.players[0].inventory[&Good::Wood],
            wood_before + 1
        );
        let trace = game
            .state
            .trace
            .iter()
            .find(|entry| {
                entry.boundary == Some(Boundary::After)
                    && entry
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.target == "field-plow")
            })
            .expect("completed field plow trace");
        assert!(matches!(
            trace.farm.as_ref().map(|fact| &fact.plan),
            Some(FarmPlan::Plow { cells, .. }) if cells.len() == 1
        ));
    }
    #[test]
    fn another_players_fence_build_uses_the_completed_segment_count() {
        let mut game = fixture("fences", goods(&[(Good::Wood, 6)]));
        activate_occupation(&mut game, 1, CardId::FenceBuilder);
        let mut edges = cell(2).edges().to_vec();
        for edge in cell(7).edges() {
            if let Some(index) = edges.iter().position(|existing| *existing == edge) {
                edges.remove(index);
            } else {
                edges.push(edge);
            }
        }
        assert_eq!(edges.len(), 6);
        let wood_before = game.state.players[1]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0);

        start(&mut game, "fences");
        choose_farm(&mut game, FarmPlan::Fence { edges });
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "fence-build");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.player, 1);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::FenceBuilder);
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: timing.choices[0].key,
            },
        );
        settle(&mut game);
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            wood_before + 2
        );
    }
    #[test]
    fn stable_batch_opens_one_stockman_receipt_for_each_crossed_threshold() {
        let mut game = fixture("build_rooms_or_stables", goods(&[(Good::Wood, 8)]));
        activate_occupation(&mut game, 0, CardId::Stockman);
        start(&mut game, "build_rooms_or_stables");
        choose_farm(
            &mut game,
            FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(2), cell(3), cell(4), cell(5)],
            },
        );

        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "stable-build");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.player, 0);
        assert_eq!(timing.choices.len(), 3);
        let receipts = timing
            .choices
            .iter()
            .map(|choice| {
                assert_eq!(choice.source_card, CardId::Stockman);
                match &choice.effect {
                    TimingEffect::Receive { goods } => goods.clone(),
                    _ => {
                        panic!("stockman receipt is fixed")
                    }
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            receipts,
            vec![
                goods(&[(Good::Cattle, 1)]),
                goods(&[(Good::Boar, 1)]),
                goods(&[(Good::Sheep, 1)]),
            ]
        );
    }
    #[test]
    fn another_players_family_growth_opens_the_midwife_reaction() {
        let mut game = fixture("p5_occupation_or_family_growth", Inventory::new());
        activate_occupation(&mut game, 1, CardId::Midwife);
        game.state.round = 5;
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Build {
                rooms: vec![cell(2)],
                stables: vec![],
            })
            .unwrap()
            .0;
        let food_before = game.state.players[1].inventory[&Good::Food];

        start(&mut game, "p5_occupation_or_family_growth");
        apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
        settle(&mut game);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "family-growth");
        assert_eq!(timing.boundary, Boundary::After);
        assert_eq!(timing.player, 1);
        assert_eq!(timing.choices.len(), 1);
        assert_eq!(timing.choices[0].source_card, CardId::Midwife);
        assert_eq!(
            timing.choices[0].effect,
            TimingEffect::Receive {
                goods: goods(&[(Good::Food, 1)])
            }
        );
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 1,
                key: timing.choices[0].key,
            },
        );
        settle(&mut game);
        assert_eq!(
            game.state.players[1].inventory[&Good::Food],
            food_before + 1
        );
    }
    #[test]
    fn plow_and_sow_accepts_both_orders_with_one_shared_action_and_no_repeated_branch() {
        for sow_first in [true, false] {
            let mut game = fixture("plow_and_sow", goods(&[(Good::Grain, 2)]));
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell(2)],
                })
                .unwrap()
                .0;
            let before = game.state.clone();
            start(&mut game, "plow_and_sow");
            reject(&mut game, Command::FinishAction { player: 0 });
            let action = game.state.pending.as_ref().unwrap().action_event_id;
            if sow_first {
                choose_farm(&mut game, sow_at(2));
            }
            choose_farm(
                &mut game,
                FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell(3)],
                },
            );
            if !sow_first {
                choose_farm(
                    &mut game,
                    FarmPlan::Sow {
                        plantings: vec![
                            Planting {
                                site: (cell(2)).into(),
                                crop: Crop::Grain,
                            },
                            Planting {
                                site: (cell(3)).into(),
                                crop: Crop::Grain,
                            },
                        ],
                    },
                );
            }
            assert_eq!(
                game.state.pending.as_ref().unwrap().progress,
                ActionProgress::PlowAndSow {
                    plowed: true,
                    sown: true
                }
            );
            reject(
                &mut game,
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    room_costs: vec![],
                    player: 0,
                    plan: FarmPlan::Plow {
                        source: crate::PlowSource::Ordinary,
                        cells: vec![cell(4)],
                    },
                },
            );
            reject(
                &mut game,
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    room_costs: match &sow_at(3) {
                        crate::farm::FarmPlan::Build { rooms, .. } => {
                            vec![crate::cards::RoomCostChoice::Ordinary; rooms.len()]
                        }
                        _ => vec![],
                    },
                    player: 0,
                    plan: sow_at(3),
                },
            );
            assert_eq!(
                game.legal_actions(),
                vec![Command::FinishAction { player: 0 }]
            );
            apply(&mut game, Command::FinishAction { player: 0 });
            settle(&mut game);
            let operations: Vec<_> = game
                .state
                .trace
                .iter()
                .filter(|e| {
                    e.boundary == Some(Boundary::After)
                        && e.operation.as_ref().is_some_and(|op| {
                            matches!(op.target.as_str(), "field-plow" | "crop-sow")
                        })
                })
                .collect();
            assert_eq!(operations.len(), 2);
            assert!(
                operations
                    .iter()
                    .all(|e| e.operation.as_ref().unwrap().parent_event_id == Some(action))
            );
            assert_eq!(
                operations[0].operation.as_ref().unwrap().target,
                if sow_first { "crop-sow" } else { "field-plow" }
            );
            apply(&mut game, Command::Undo { player: 0 });
            assert_eq!(game.state, before);
            assert!(game.record().commands.is_empty());
        }
    }
    #[test]
    fn single_and_or_branch_can_finish_and_cannot_skip_mandatory_renovation() {
        for sow_only in [true, false] {
            let mut game = fixture("plow_and_sow", goods(&[(Good::Grain, 1)]));
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: vec![cell(2)],
                })
                .unwrap()
                .0;
            start(&mut game, "plow_and_sow");
            choose_farm(
                &mut game,
                if sow_only {
                    sow_at(2)
                } else {
                    FarmPlan::Plow {
                        source: crate::PlowSource::Ordinary,
                        cells: vec![cell(3)],
                    }
                },
            );
            apply(&mut game, Command::FinishAction { player: 0 });
            settle(&mut game);
            assert!(game.state.pending.is_none());
        }
        for space in ["renovate_then_improvement", "renovate_then_fences"] {
            let mut game = fixture(
                space,
                goods(&[(Good::Clay, 4), (Good::Reed, 1), (Good::Wood, 4)]),
            );
            start(&mut game, space);
            reject(&mut game, Command::FinishAction { player: 0 });
            reject(
                &mut game,
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Fireplace2,
                    cost: CostChoice::Resources,
                },
            );
            reject(
                &mut game,
                Command::ChooseFarm {
                    decline_hedge_keeper: false,
                    construction_payment: None,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    room_costs: vec![],
                    player: 0,
                    plan: FarmPlan::Fence {
                        edges: cell(2).edges().to_vec(),
                    },
                },
            );
            choose_farm(
                &mut game,
                FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                },
            );
            assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
            apply(&mut game, Command::FinishAction { player: 0 });
            settle(&mut game);
            assert!(game.state.pending.is_none());
        }
    }
    #[test]
    fn renovation_finishes_before_optional_major_and_quotes_only_remaining_resources() {
        let mut game = fixture(
            "renovate_then_improvement",
            goods(&[(Good::Clay, 4), (Good::Reed, 1), (Good::Grain, 1)]),
        );
        let before = game.state.clone();
        start(&mut game, "renovate_then_improvement");
        apply(
            &mut game,
            Command::ChooseFarm {
                decline_hedge_keeper: false,
                construction_payment: None,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                room_costs: vec![],
                player: 0,
                plan: FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                },
            },
        );
        while game.state.pending.as_ref().unwrap().stage != Stage::FarmAfter {
            apply(&mut game, Command::Advance);
        }
        reject(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Fireplace2,
                cost: CostChoice::Resources,
            },
        );
        apply(&mut game, Command::Advance);
        assert_eq!(game.state.players[0].inventory[&Good::Clay], 2);
        assert!(game.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card: CardId::Fireplace2,
            cost: CostChoice::Resources
        }));
        assert!(!game.legal_actions().iter().any(|c| matches!(
            c,
            Command::ChooseCard {
                card: CardId::Fireplace3,
                ..
            }
        )));
        let mut unaffordable = game.clone();
        let unchanged = unaffordable.state.clone();
        assert!(
            unaffordable
                .apply(
                    "unaffordable-fireplace",
                    Command::ChooseCard {
                        player: 0,
                        card: CardId::Fireplace3,
                        cost: CostChoice::Resources,
                    },
                )
                .is_err()
        );
        assert_eq!(unaffordable.state, unchanged);

        apply(
            &mut unaffordable,
            Command::ChooseCard {
                player: 0,
                card: CardId::Fireplace2,
                cost: CostChoice::Resources,
            },
        );
        while unaffordable.state.pending.as_ref().unwrap().stage != Stage::CardPaymentBody {
            apply(&mut unaffordable, Command::Advance);
        }
        unaffordable.state.players[0]
            .inventory
            .insert(Good::Clay, 1);
        apply(&mut unaffordable, Command::Advance);
        assert_eq!(
            unaffordable.state.pending.as_ref().unwrap().stage,
            Stage::ActionChoice
        );
        assert!(
            unaffordable
                .state
                .pending
                .as_ref()
                .unwrap()
                .card_play
                .is_none()
        );
        assert!(!unaffordable.legal_actions().iter().any(|command| matches!(
            command,
            Command::ChooseCard {
                card: CardId::Fireplace2,
                ..
            }
        )));
        assert_eq!(unaffordable.state.players[0].inventory[&Good::Clay], 1);
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Fireplace2,
                cost: CostChoice::Resources,
            },
        );
        settle(&mut game);
        assert!(game.state.pending.is_none());
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Fireplace2)
        );
        assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
        let afters: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|e| e.boundary == Some(Boundary::After))
            .filter_map(|e| e.operation.as_ref())
            .collect();
        let renovation = afters
            .iter()
            .find(|e| e.target == "house-renovate")
            .unwrap();
        let card = afters.iter().find(|e| e.target == "card-play").unwrap();
        assert_eq!(renovation.parent_event_id, card.parent_event_id);
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before);
        assert!(game.record().commands.is_empty());
    }
    #[test]
    fn renovation_oven_child_and_renovation_fences_preserve_the_same_placement_attempt() {
        let mut oven = fixture(
            "renovate_then_improvement",
            goods(&[
                (Good::Clay, 5),
                (Good::Reed, 1),
                (Good::Stone, 1),
                (Good::Grain, 1),
            ]),
        );
        let before = oven.state.clone();
        start(&mut oven, "renovate_then_improvement");
        choose_farm(
            &mut oven,
            FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        );
        apply(
            &mut oven,
            Command::ChooseCard {
                player: 0,
                card: CardId::ClayOven,
                cost: CostChoice::Resources,
            },
        );
        settle(&mut oven);
        assert!(oven.baking_observation().unwrap().may_decline);
        apply(
            &mut oven,
            Command::BeginBake {
                player: 0,
                card: CardId::ClayOven,
                recipe_index: 0,
                units: 1,
            },
        );
        settle(&mut oven);
        apply(&mut oven, Command::FinishBake { player: 0 });
        settle(&mut oven);
        assert!(oven.state.pending.is_none());
        apply(&mut oven, Command::Undo { player: 0 });
        assert_eq!(oven.state, before);
        assert!(oven.record().commands.is_empty());
        let mut fences = fixture(
            "renovate_then_fences",
            goods(&[(Good::Clay, 2), (Good::Reed, 1), (Good::Wood, 4)]),
        );
        let before = fences.state.clone();
        start(&mut fences, "renovate_then_fences");
        choose_farm(
            &mut fences,
            FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        );
        let plan = fences
            .legal_actions()
            .into_iter()
            .find_map(|c| {
                if let Command::ChooseFarm {
                    wood_carver: None,
                    plan: plan @ FarmPlan::Fence { .. },
                    ..
                } = c
                {
                    Some(plan)
                } else {
                    None
                }
            })
            .unwrap();
        choose_farm(&mut fences, plan);
        assert!(fences.state.pending.is_none());
        assert_eq!(fences.state.players[0].farm.fences().len(), 4);
        assert_eq!(fences.state.players[0].inventory.get(&Good::Wood), None);
        assert_eq!(
            fences
                .state
                .trace
                .iter()
                .filter(|e| e.boundary == Some(Boundary::After)
                    && e.operation
                        .as_ref()
                        .is_some_and(|op| op.target == "action-use"))
                .count(),
            1
        );
        apply(&mut fences, Command::Undo { player: 0 });
        assert_eq!(fences.state, before);
        assert!(fences.record().commands.is_empty());
    }

    #[test]
    fn farm_space_existence_check_matches_complete_choices_and_compound_order() {
        let mut game = fixture(
            "fences",
            goods(&[
                (Good::Wood, 15),
                (Good::Clay, 5),
                (Good::Reed, 2),
                (Good::Grain, 2),
                (Good::Vegetable, 1),
            ]),
        );
        for space in [
            "build_rooms_or_stables",
            "plow_field",
            "sow_and_bake",
            "fences",
            "renovate_then_improvement",
            "renovate_then_fences",
            "plow_and_sow",
            "p5_build_room_or_traveling_players",
        ] {
            let expected = !game.farm_choices(0, space).is_empty()
                || (space == "sow_and_bake" && !game.begin_bake_candidates(0).is_empty())
                || (space == "p5_build_room_or_traveling_players"
                    && !game.traveling_goods().is_empty());
            assert_eq!(game.has_farm_action(0, space), expected, "{space}");
        }

        let (clay_farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap();
        game.state.players[0].farm = clay_farm;
        game.state.players[0].inventory = goods(&[(Good::Wood, 15), (Good::Reed, 1)]);
        assert!(
            game.state.players[0].farm.has_legal_fence_plan(
                game.state.players[0]
                    .inventory
                    .get(&Good::Wood)
                    .copied()
                    .unwrap_or(0)
            )
        );
        assert!(game.farm_choices(0, "renovate_then_fences").is_empty());
        assert!(!game.has_farm_action(0, "renovate_then_fences"));

        let (field_farm, _) = Farm::new()
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![CellId::new(4, 2).unwrap()],
            })
            .unwrap();
        let remaining = field_farm.construction_empty_cells();
        let (full_farm, _) = field_farm
            .plan(FarmPlan::Build {
                rooms: remaining,
                stables: vec![],
            })
            .unwrap();
        game.state.players[0].farm = full_farm;
        game.state.players[0].inventory = goods(&[(Good::Grain, 1)]);
        let choices = game.farm_choices(0, "plow_and_sow");
        assert!(choices.iter().any(|plan| matches!(
            &plan.plan,
            FarmPlan::Sow { .. } | FarmPlan::SowWithSmallholder { .. }
        )));
        assert!(
            !choices
                .iter()
                .any(|plan| matches!(&plan.plan, FarmPlan::Plow { .. }))
        );
        assert!(game.has_farm_action(0, "plow_and_sow"));
    }
}
