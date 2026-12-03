use crate::action_spaces::{ActionSpaceSource, CardActionSpaceChoice, NIGHT_WATCH_SPACE};
use crate::rounds::{LifecycleEffect, LifecycleStep};
use crate::{
    CardId, Command, Game, Good, GoodsFact, GoodsSource, LifecycleResult, RuleError, goods,
};

impl Game {
    pub(crate) fn night_watch_bundle(bundle: &GoodsFact) -> bool {
        bundle.base
            && bundle.cause.space == NIGHT_WATCH_SPACE
            && matches!(&bundle.from, GoodsSource::ActionSpace { space } if space == NIGHT_WATCH_SPACE)
            && bundle.goods.get(&Good::Grain).copied().unwrap_or(0) > 0
    }

    pub(crate) fn queue_night_watch_exchange(
        &mut self,
        player: usize,
        bundle: &GoodsFact,
        queue_index: usize,
    ) -> Result<(), RuleError> {
        if !Self::night_watch_bundle(bundle) {
            return Ok(());
        }
        let source = self
            .state
            .spaces
            .iter()
            .find_map(|space| match space.source {
                ActionSpaceSource::Card { source }
                    if space.id == NIGHT_WATCH_SPACE && source.card == CardId::NightWatch =>
                {
                    Some(source)
                }
                _ => None,
            })
            .ok_or_else(|| {
                RuleError::InvalidDecision("Night Watch receipt has no card space".into())
            })?;
        let grain = bundle.goods[&Good::Grain];
        let operation = self.operation("night-watch-exchange", Some(bundle.receive_event_id))?;
        let step = LifecycleStep::new(
            self.state.phase,
            self.state.round,
            &operation,
            None,
            Some(player),
            LifecycleEffect::AwaitNightWatchExchange {
                player,
                source,
                grain,
            },
        );
        self.state.lifecycle.insert(queue_index, step);
        Ok(())
    }

    pub(crate) fn night_watch_choices(&self) -> Option<Vec<Command>> {
        let LifecycleEffect::AwaitNightWatchExchange { player, grain, .. } =
            self.state.lifecycle.front()?.effect
        else {
            return None;
        };
        let available = self.state.players[player]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0);
        Some(
            (0..=grain.min(available))
                .map(|amount| Command::ChooseCardActionSpace {
                    player,
                    choice: CardActionSpaceChoice::ExchangeNightWatchGrain { amount },
                })
                .collect(),
        )
    }

    pub(crate) fn choose_night_watch_exchange(
        &mut self,
        player: usize,
        amount: u32,
    ) -> Result<(), RuleError> {
        let command = Command::ChooseCardActionSpace {
            player,
            choice: CardActionSpaceChoice::ExchangeNightWatchGrain { amount },
        };
        if !self
            .night_watch_choices()
            .is_some_and(|choices| choices.contains(&command))
        {
            return Err(RuleError::InvalidDecision(
                "Night Watch can exchange only the grain just received".into(),
            ));
        }
        let mut step = self
            .state
            .lifecycle
            .pop_front()
            .expect("validated Night Watch exchange");
        let LifecycleEffect::AwaitNightWatchExchange { source, .. } = step.effect else {
            unreachable!("validated exchange")
        };
        crate::farm_actions::pay_inventory(
            &mut self.state.players[player].inventory,
            &goods(&[(Good::Grain, amount)]),
        )?;
        step.event.result = Some(LifecycleResult::NightWatchExchange {
            source,
            bonus_points: amount,
        });
        self.state.lifecycle_trace.push(step.event);
        self.refresh_lifecycle_state();
        Ok(())
    }
}
