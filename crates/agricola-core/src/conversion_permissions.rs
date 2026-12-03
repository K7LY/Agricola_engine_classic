use crate::*;
impl Game {
    pub(crate) fn vegetarian_animal_food_forbidden(&self, player: usize) -> bool {
        self.state
            .card_table
            .has_played_occupation(player, CardId::Vegetarian)
            || self
                .state
                .card_table
                .occupation_lease()
                .is_some_and(|lease| {
                    lease.source.jack.owner == player
                        && lease.source.copied.card == CardId::Vegetarian
                        && self.state.card_table.rule_source_live(lease.rule_source())
                })
    }
    pub(crate) fn sixth_sense_protects_good(&self, player: usize, good: Good) -> bool {
        cards::SIXTH_SENSE_GOODS.contains(&good)
            && self.state.players[player].inventory.get(&good) == Some(&1)
            && self
                .state
                .card_table
                .effect_is_active(CardId::SixthSenseAcademy)
            && self
                .state
                .card_table
                .owned(player)
                .is_ok_and(|owned| owned.contains(&CardId::SixthSenseAcademy))
    }
    fn academy_allows_personal_conversion(
        &self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
        deferred_output: &Inventory,
    ) -> bool {
        let food = output.get(&Good::Food).copied().unwrap_or(0) > 0
            || deferred_output.get(&Good::Food).copied().unwrap_or(0) > 0;
        !food
            || !input
                .iter()
                .any(|(&good, &amount)| amount > 0 && self.sixth_sense_protects_good(player, good))
    }
    pub(crate) fn require_academy_conversion(
        &self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
        deferred_output: &Inventory,
    ) -> Result<(), RuleError> {
        if !self.academy_allows_personal_conversion(player, input, output, deferred_output) {
            return Err(RuleError::InvalidDecision(
                "6th Sense Academy protects the sole good in personal supply".into(),
            ));
        }
        Ok(())
    }
    pub(crate) fn conversion_permitted(
        &self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
    ) -> bool {
        cards::conversion_is_permitted(
            self.vegetarian_animal_food_forbidden(player),
            input,
            output,
            &Inventory::new(),
        ) && self.academy_allows_personal_conversion(player, input, output, &Inventory::new())
    }
    pub(crate) fn require_permitted_conversion(
        &self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        self.require_academy_conversion(player, input, output, &Inventory::new())?;
        if self.conversion_permitted(player, input, output) {
            Ok(())
        } else {
            Err(RuleError::InvalidDecision(
                "animal-to-food conversion is forbidden".into(),
            ))
        }
    }
}
