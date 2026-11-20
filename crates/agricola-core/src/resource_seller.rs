use super::*;
use std::collections::{BTreeSet, HashMap};

pub(crate) const TOP_FIRST: [Good; 7] = [
    Good::Wood,
    Good::Clay,
    Good::Reed,
    Good::Clay,
    Good::Stone,
    Good::Clay,
    Good::Stone,
];
const BUILDING: [Good; 4] = [Good::Wood, Good::Clay, Good::Reed, Good::Stone];

pub(crate) fn choices(top_first: &[Good], position: u32, received: &Inventory) -> Vec<Inventory> {
    let remaining = top_first.get(position as usize..).unwrap_or_default();
    if remaining.is_empty() || received.get(&remaining[0]).copied().unwrap_or(0) == 0 {
        return vec![];
    }
    // Beyond the remaining stack's demand, extra identical units only witness
    // that this resource can be received before a later matching top marker.
    let counts = BUILDING.map(|good| {
        received
            .get(&good)
            .copied()
            .unwrap_or(0)
            .min(remaining.iter().filter(|&&item| item == good).count() as u32 + 1) as u8
    });
    fn outcomes(
        stack: &[Good],
        position: usize,
        counts: [u8; 4],
        memo: &mut HashMap<(usize, [u8; 4]), BTreeSet<usize>>,
    ) -> BTreeSet<usize> {
        if let Some(found) = memo.get(&(position, counts)) {
            return found.clone();
        }
        let mut found = BTreeSet::new();
        if counts.iter().all(|&count| count == 0) {
            found.insert(position);
        }
        for (index, &count) in counts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            let mut rest = counts;
            rest[index] -= 1;
            let next = position + usize::from(stack.get(position) == Some(&BUILDING[index]));
            found.extend(outcomes(stack, next, rest, memo));
        }
        memo.insert((position, counts), found.clone());
        found
    }
    outcomes(remaining, 0, counts, &mut HashMap::new())
        .into_iter()
        .map(|count| {
            let mut result = Inventory::new();
            for &good in &remaining[..count] {
                *result.entry(good).or_default() += 1;
            }
            result
        })
        .collect()
}

impl Game {
    pub(crate) fn commit_resource_stock(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
        position: u32,
        selected: &Inventory,
    ) -> Result<GoodsSource, RuleError> {
        let received = self.resource_stock_receipt(player, source)?;
        if !source.key_matches_source()
            || source.source.user() != player
            || !self.state.card_table.rule_source_live(source.source)
            || source.card() != CardId::ResourceSeller
            || self.source_uses(source.use_key()) != position
            || !choices(&TOP_FIRST, position, &received).contains(selected)
        {
            return Err(RuleError::InvalidDecision(
                "resource stock source or receipt changed".into(),
            ));
        }
        for (good, amount) in selected {
            self.state.players[player]
                .inventory
                .get(good)
                .copied()
                .unwrap_or(0)
                .checked_add(*amount)
                .ok_or_else(|| {
                    RuleError::InvalidDecision("resource stock receipt overflows".into())
                })?;
        }
        for _ in 0..selected.values().sum::<u32>() {
            self.record_source_use(source.use_key(), None)?;
        }
        add_goods(&mut self.state.players[player].inventory, selected);
        Ok(GoodsSource::CardStock {
            card: source.source.stock().card,
            activation_event_id: source.source.stock().activation_event_id,
        })
    }
}
