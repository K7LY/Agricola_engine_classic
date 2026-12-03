use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraisineRoute {
    pub second: String,
    pub leave_first: [Good; 2],
    pub leave_second: [Good; 2],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DraisinePlacement {
    pub(crate) person: WorkerPlacement,
    pub(crate) worker_event_id: u64,
    pub(crate) first_action: u64,
    pub(crate) second_action: Option<u64>,
    pub(crate) first: String,
    pub(crate) route: DraisineRoute,
    pub(crate) second_permission: Option<stored_goods::PlacementPermission>,
}

fn pairs(stock: &Inventory) -> Vec<[Good; 2]> {
    stock
        .iter()
        .flat_map(|(&first, &count)| {
            stock
                .range(first..)
                .filter_map(move |(&second, &available)| {
                    (count > 0 && available > u32::from(first == second)).then_some([first, second])
                })
        })
        .collect()
}

fn substitutes_pile(permission: Option<stored_goods::PlacementPermission>) -> bool {
    matches!(permission, Some(stored_goods::PlacementPermission::SourceAccess(source))
        if source.card() == CardId::Cowboy)
}

impl Game {
    pub(crate) fn draisine_routes(&self, player: usize, event: u64) -> Vec<DraisineRoute> {
        let Some(pending) = self.state.pending.as_ref().filter(|p| {
            p.player == player
                && p.worker_event_id == event
                && p.stage == Stage::WorkerPlaceBody
                && !substitutes_pile(p.placement_permission)
        }) else {
            return vec![];
        };
        let Some(first) = self
            .state
            .spaces
            .iter()
            .find(|s| s.id == pending.space && !s.refill.is_empty())
        else {
            return vec![];
        };
        let left = pairs(&first.accumulation);
        if left.is_empty() {
            return vec![];
        }
        let mut choices = Vec::new();
        for second in &self.state.spaces {
            if second.refill.is_empty()
                || !second.implementation.usable()
                || !board_layout::adjacent_on_same_board(
                    &first.id,
                    &second.id,
                    &self.round_order,
                    self.green_action_layout(),
                )
            {
                continue;
            }
            let Ok(access) = self.placement_permission(player, pending.worker, &second.id) else {
                continue;
            };
            if substitutes_pile(access) || self.action_space_fee(player, &second.id).is_err() {
                continue;
            }
            if matches!(
                (access, pending.placement_permission),
                (
                    Some(stored_goods::PlacementPermission::StoredFood { .. }),
                    Some(stored_goods::PlacementPermission::StoredFood { .. })
                )
            ) {
                continue;
            }
            for leave_second in pairs(&second.accumulation) {
                for &leave_first in &left {
                    choices.push(DraisineRoute {
                        second: second.id.clone(),
                        leave_first,
                        leave_second,
                    });
                }
            }
        }
        choices
    }

    pub(crate) fn commit_draisine_route(&mut self, route: DraisineRoute) -> Result<(), RuleError> {
        let first = self.state.pending.as_ref().expect("qualified placement");
        let mut second = first.clone();
        second.space = route.second.clone();
        second.placement_permission =
            self.placement_permission(first.player, first.worker, &second.space)?;
        let mut placement = DraisinePlacement {
            person: WorkerPlacement {
                player: first.player,
                worker: first.worker,
            },
            worker_event_id: first.worker_event_id,
            first_action: first.action_event_id,
            second_action: None,
            first: first.space.clone(),
            route,
            second_permission: second.placement_permission,
        };
        self.queue_placement_stock_payment(&mut second)?;
        placement.second_permission = second.placement_permission;
        self.state.round_context.draisine_placements.push(placement);
        Ok(())
    }

    pub(crate) fn draisine_occupants<'a>(
        &'a self,
        space: &'a str,
    ) -> impl Iterator<Item = WorkerPlacement> + 'a {
        self.state
            .round_context
            .draisine_placements
            .iter()
            .filter(move |pair| {
                pair.route.second == space
                    && self.state.players[pair.person.player]
                        .person_location(pair.person.worker)
                        .and_then(|p| p.as_deref())
                        == Some(pair.first.as_str())
            })
            .map(|pair| pair.person.clone())
    }

    pub(crate) fn check_draisine_placement(&self, first: &Pending) -> Result<(), RuleError> {
        if let Some(pair) = self
            .state
            .round_context
            .draisine_placements
            .iter()
            .find(|p| p.first_action == first.action_event_id)
        {
            let mut second = first.clone();
            second.space = pair.route.second.clone();
            second.completion = PendingCompletion::WorkHandoff;
            second.placement_permission = pair.second_permission;
            self.validate_placement_permission(&second)?;
        }
        Ok(())
    }

    pub(crate) fn forget_previous_draisine(&mut self, pending: &Pending) {
        self.state.round_context.draisine_placements.retain(|p| {
            p.person.player != pending.player
                || p.person.worker != pending.worker
                || p.worker_event_id == pending.worker_event_id
        });
    }

    pub(crate) fn prepare_draisine_take(
        &mut self,
        pending: &mut Pending,
    ) -> Result<bool, RuleError> {
        let Some(leave) = self
            .state
            .round_context
            .draisine_placements
            .iter()
            .find_map(|p| {
                if p.first_action == pending.action_event_id {
                    Some(p.route.leave_first)
                } else if p.second_action == Some(pending.action_event_id) {
                    Some(p.route.leave_second)
                } else {
                    None
                }
            })
        else {
            return Ok(false);
        };
        if pending.space == "p5_build_room_or_traveling_players" {
            let inventory = self
                .state
                .spaces
                .iter()
                .find(|a| a.id == pending.space)
                .expect("board space")
                .accumulation
                .clone();
            self.prepare_traveling_players_take(pending, inventory)?;
        }
        let bundle = pending
            .bundles
            .iter_mut()
            .find(|b| matches!(&b.from,GoodsSource::ActionSpace{space} if space == &pending.space))
            .ok_or_else(|| {
                RuleError::InvalidDecision("Draisine requires an accumulation pile".into())
            })?;
        for good in leave {
            farm_actions::pay_inventory(&mut bundle.goods, &goods(&[(good, 1)]))?;
        }
        Ok(true)
    }

    pub(crate) fn draisine_continuation(&self, pending: &Pending) -> Option<DraisinePlacement> {
        self.state
            .round_context
            .draisine_placements
            .iter()
            .find(|p| {
                p.second_action.is_none()
                    && (p.first_action == pending.action_event_id
                        || pending.golem_repeat.is_some_and(|r| {
                            r.stage == golem::RepeatStage::Second
                                && r.first_action_event_id == p.first_action
                        }))
            })
            .cloned()
    }

    pub(crate) fn begin_draisine_second(
        &mut self,
        first: Pending,
        pair: DraisinePlacement,
    ) -> Result<(), RuleError> {
        let second = self
            .state
            .spaces
            .iter()
            .find(|s| s.id == pair.route.second)
            .cloned()
            .ok_or_else(|| RuleError::UnknownSpace(pair.route.second.clone()))?;
        let fee = self.action_space_fee(first.player, &second.id)?;
        self.begin_action_resolution(
            pair.person,
            second,
            pair.second_permission,
            fee,
            first.completion,
            None,
            Some((first.work_turn_event_id, first.worker_event_id)),
        )?;
        let second = self.state.pending.as_mut().expect("quoted adjacent action");
        second.worker_event_id = first.worker_event_id;
        second.action_use.placement = first.action_use.placement;
        second.suspended_pending = first.suspended_pending;
        second.suspended_lifecycle = first.suspended_lifecycle;
        self.state
            .round_context
            .draisine_placements
            .iter_mut()
            .find(|p| p.first_action == pair.first_action)
            .expect("current route")
            .second_action = Some(second.action_event_id);
        Ok(())
    }
}
