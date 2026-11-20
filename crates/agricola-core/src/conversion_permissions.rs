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
        )
    }
    pub(crate) fn require_permitted_conversion(
        &self,
        player: usize,
        input: &Inventory,
        output: &Inventory,
    ) -> Result<(), RuleError> {
        check_player(player)?;
        if self.conversion_permitted(player, input, output) {
            Ok(())
        } else {
            Err(RuleError::InvalidDecision(
                "animal-to-food conversion is forbidden".into(),
            ))
        }
    }
}
