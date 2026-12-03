use crate::{
    CardId, Game, GoodsSource, Inventory, LifecycleResult, RuleError, Stage,
    farm::{Animal, AnimalCapacity, AnimalPen},
};

const HOME_ZOO: AnimalPen = AnimalPen::Card {
    card: CardId::HomeZoo,
};
const SPECIES: [Animal; 3] = [Animal::Sheep, Animal::Boar, Animal::Cattle];

impl Game {
    pub(crate) fn home_zoo_animals(&self, player: usize) -> Inventory {
        if self
            .state
            .card_table
            .rule_source(player, CardId::HomeZoo)
            .is_none()
        {
            return Inventory::new();
        }
        self.state.players[player]
            .housing
            .iter()
            .filter(|placement| placement.pen == HOME_ZOO)
            .map(|placement| (placement.animal.good(), placement.count))
            .collect()
    }

    pub(crate) fn restrict_home_zoo_capacity(
        &self,
        player: usize,
        receipt_event_id: Option<u64>,
        capacities: &mut [AnimalCapacity],
    ) {
        let Some(zoo) = capacities
            .iter_mut()
            .find(|capacity| capacity.pen == HOME_ZOO)
        else {
            return;
        };
        let residents = self.home_zoo_animals(player);
        let receipts =
            receipt_event_id.and_then(|event_id| self.home_zoo_receipt(player, event_id));
        zoo.capacities = SPECIES.map(|animal| {
            let good = animal.good();
            u32::from(
                residents.contains_key(&good)
                    || receipts.is_some_and(|goods| goods.contains_key(&good)),
            )
        });
    }

    fn home_zoo_receipt(&self, player: usize, event_id: u64) -> Option<&Inventory> {
        let accumulated = |from: &GoodsSource| {
            matches!(from, GoodsSource::ActionSpace { space }
            if self.state.spaces.iter().any(|candidate| candidate.id == *space && !candidate.refill.is_empty()))
        };
        self.state
            .trace
            .iter()
            .rev()
            .find(|event| {
                event.actor == player
                    && event.stage == Stage::GoodsReceiveBody
                    && event
                        .operation
                        .as_ref()
                        .is_some_and(|op| op.event_id == event_id)
            })
            .and_then(|event| {
                event
                    .goods
                    .iter()
                    .find(|bundle| accumulated(&bundle.from))
                    .map(|bundle| &bundle.goods)
            })
            .or_else(|| {
                self.state
                    .lifecycle_trace
                    .iter()
                    .rev()
                    .find(|event| {
                        event.actor == Some(player)
                            && event.boundary.is_none()
                            && event.operation.event_id == event_id
                    })
                    .and_then(|event| match event.result.as_ref()? {
                        LifecycleResult::ImmediateCardReceipt { from, goods, .. }
                        | LifecycleResult::AbilityReceipt { from, goods, .. }
                            if accumulated(from) =>
                        {
                            Some(goods)
                        }
                        LifecycleResult::DeferredActionReceipt { receipt, bundle_id } => receipt
                            .bundles
                            .iter()
                            .find(|bundle| {
                                bundle.bundle_id == *bundle_id && accumulated(&bundle.from)
                            })
                            .map(|bundle| &bundle.goods),
                        _ => None,
                    })
            })
    }

    pub(crate) fn remove_home_zoo_animal(
        &mut self,
        player: usize,
        input: &Inventory,
    ) -> Result<(), RuleError> {
        if self.state.round != 14
            || input.len() != 1
            || input.values().next() != Some(&1)
            || self
                .state
                .card_table
                .rule_source(player, CardId::HomeZoo)
                .is_none()
        {
            return Err(RuleError::InvalidDecision(
                "Home Zoo requires one animal in the final harvest".into(),
            ));
        }
        let actor = &mut self.state.players[player];
        let index = actor
            .housing
            .iter()
            .position(|placement| {
                placement.pen == HOME_ZOO
                    && placement.count == 1
                    && input.contains_key(&placement.animal.good())
            })
            .ok_or_else(|| RuleError::InvalidDecision("Home Zoo animal is unavailable".into()))?;
        actor.housing.remove(index);
        Ok(())
    }
}
