//! Mail remains separate from action-space accumulation until bought.
use super::*;
use crate::card_table::CardPlayHistory;

const MAIL: [(Good, u32); 4] = [
    (Good::Wood, 2),
    (Good::Clay, 2),
    (Good::Reed, 1),
    (Good::Stone, 1),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailLot {
    pub source: CardPlayHistory,
    pub space: String,
    pub goods: Inventory,
}

impl Game {
    fn mail_source_live(&self, source: CardPlayHistory) -> bool {
        self.state
            .card_table
            .physical_rule_source(source.owner, CardId::Mailman)
            .is_some_and(|current| {
                source.card == CardId::Mailman && source.event_id == current.activation_event_id
            })
    }

    pub(crate) fn mail_placements(&self, source: CardPlayHistory) -> Vec<ImmediateCardOption> {
        if !self.mail_source_live(source) {
            return vec![];
        }
        let placed: Vec<_> = self
            .state
            .mail_lots
            .iter()
            .filter(|lot| lot.source == source)
            .collect();
        let Some(&(good, _)) = MAIL.get(placed.len()) else {
            return vec![];
        };
        self.state
            .spaces
            .iter()
            .filter(|space| {
                space.source == action_spaces::ActionSpaceSource::Board
                    && space.implementation.usable()
                    && placed.iter().all(|lot| lot.space != space.id)
            })
            .map(|space| ImmediateCardOption::PlaceMail {
                good,
                space: space.id.clone(),
            })
            .collect()
    }

    pub(crate) fn place_mail(
        &mut self,
        source: CardPlayHistory,
        good: Good,
        space: String,
    ) -> Result<(), RuleError> {
        if !self
            .mail_placements(source)
            .contains(&ImmediateCardOption::PlaceMail {
                good,
                space: space.clone(),
            })
        {
            return Err(RuleError::InvalidDecision(
                "mail requires a different revealed action space".into(),
            ));
        }
        let amount = MAIL
            .iter()
            .find(|&&(resource, _)| resource == good)
            .expect("qualified mail")
            .1;
        self.state.mail_lots.push(MailLot {
            source,
            space,
            goods: goods(&[(good, amount)]),
        });
        Ok(())
    }

    pub(crate) fn live_mail(&self) -> impl Iterator<Item = &MailLot> {
        self.state
            .mail_lots
            .iter()
            .filter(|lot| self.mail_source_live(lot.source))
    }

    pub(crate) fn purchasable_mail(&self, buyer: usize, space: &str) -> Option<&MailLot> {
        let lot = self.live_mail().find(|lot| lot.space == space)?;
        let actor = self.state.players.get(buyer)?;
        let seller = self.state.players.get(lot.source.owner)?;
        if actor.inventory.get(&Good::Food).copied().unwrap_or(0) == 0 {
            return None;
        }
        if buyer != lot.source.owner {
            seller
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0)
                .checked_add(1)?;
        }
        for (&good, &amount) in &lot.goods {
            actor
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                .checked_add(amount)?;
        }
        Some(lot)
    }

    fn transfer_mail(&mut self, buyer: usize, lot: &MailLot) -> Result<(), RuleError> {
        if buyer != lot.source.owner {
            let fee = goods(&[(Good::Food, 1)]);
            farm_actions::pay_inventory(&mut self.state.players[buyer].inventory, &fee)?;
            add_goods(&mut self.state.players[lot.source.owner].inventory, &fee);
        }
        add_goods(&mut self.state.players[buyer].inventory, &lot.goods);
        Ok(())
    }

    pub(crate) fn mail_unlocks_space(&self, player: usize, worker: WorkerRef, space: &str) -> bool {
        let Some(lot) = self.purchasable_mail(player, space) else {
            return false;
        };
        let mut projected = self.clone();
        projected.transfer_mail(player, lot).is_ok()
            && projected.printed_space_action_available_without_mail(player, worker, space)
    }

    pub(crate) fn buy_mail(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        lot: &MailLot,
    ) -> Result<(), RuleError> {
        if !self.ability_payment_active(player, source)
            || !self.state.pending.as_ref().is_some_and(|pending| {
                pending.player == player
                    && pending.space == lot.space
                    && pending.action_event_id == source.trigger_event_id
            })
            || self.purchasable_mail(player, &lot.space) != Some(lot)
            || lot.source.event_id != source.activation_event_id()
        {
            return Err(RuleError::InvalidDecision(
                "mail offer is unavailable for this action".into(),
            ));
        }
        self.transfer_mail(player, lot)?;
        self.state.mail_lots.retain(|candidate| candidate != lot);
        Ok(())
    }
}
