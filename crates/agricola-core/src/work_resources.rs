//! Gross receipts during a work phase, including gains during another player's action.
use super::*;

const MATERIALS: [Good; 4] = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];
type WorkStock = [[u32; MATERIALS.len()]; PLAYER_COUNT];

impl Game {
    pub(crate) fn work_resource_stock_before(&self, command: &Command) -> Option<WorkStock> {
        if matches!(command, Command::Undo { .. })
            || !(self.decks.contains(&Deck::Nl)
                || self.state.card_table.was_dealt(CardId::DutchClaypipe))
        {
            return None;
        }
        // The queue's displayed phase can already name the next phase while work-end
        // reactions finish. The actual home-start boundary closes the accounting period.
        let boundary = self
            .state
            .lifecycle_trace
            .iter()
            .rev()
            .take_while(|event| event.round == self.state.round)
            .find(|event| {
                event.boundary == Some(Boundary::Start)
                    && matches!(
                        event.operation.target.as_str(),
                        "work-phase" | "return-home-phase"
                    )
            })?;
        if boundary.operation.target != "work-phase" {
            return None;
        }
        Some(std::array::from_fn(|p| {
            MATERIALS.map(|good| {
                self.state.players[p]
                    .inventory
                    .get(&good)
                    .copied()
                    .unwrap_or(0)
            })
        }))
    }

    pub(crate) fn record_work_resource_gains(&mut self, before: WorkStock, lifecycle_start: usize) {
        // A single conversion may spend and produce the same material in one body.
        // The inventory delta alone would hide the part that was replaced.
        let mut produced = [[0_u64; MATERIALS.len()]; PLAYER_COUNT];
        for event in &self.state.lifecycle_trace[lifecycle_start..] {
            let (Some(actor), None, Some(result)) = (event.actor, event.boundary, &event.result)
            else {
                continue;
            };
            let output = match result {
                LifecycleResult::TableConversion { output, .. }
                | LifecycleResult::AbilityConversion { output, .. }
                | LifecycleResult::HarvestConversion { output, .. }
                | LifecycleResult::CardConversionBatch { output, .. }
                | LifecycleResult::CardConversion { output, .. }
                | LifecycleResult::Conversion { output, .. } => output,
                LifecycleResult::StoredCropConversion { quote, .. } => &quote.output,
                _ => continue,
            };
            for (i, good) in MATERIALS.iter().enumerate() {
                produced[actor][i] += u64::from(output.get(good).copied().unwrap_or(0));
            }
        }
        for (p, original) in before.into_iter().enumerate() {
            let inventory = &self.state.players[p].inventory;
            let gained = MATERIALS
                .iter()
                .enumerate()
                .map(|(i, good)| {
                    let current = inventory.get(good).copied().unwrap_or(0);
                    u64::from(current.saturating_sub(original[i])).max(produced[p][i])
                })
                .sum::<u64>();
            self.state.work_phase_facts.players[p].building_resources_gained += gained;
        }
    }
}
