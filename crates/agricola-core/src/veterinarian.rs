//! Activation-bound bag markers, separate from live animal stock.
use super::*;
use crate::occupation_sources::RuleSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "BagWire", into = "BagWire")]
pub struct VeterinarianBag {
    sheep: u8,
    boar: u8,
    cattle: u8,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BagWire {
    sheep: u8,
    boar: u8,
    cattle: u8,
}
impl TryFrom<BagWire> for VeterinarianBag {
    type Error = &'static str;
    fn try_from(b: BagWire) -> Result<Self, Self::Error> {
        if !(1..=4).contains(&b.sheep) || !(1..=3).contains(&b.boar) || !(1..=2).contains(&b.cattle)
        {
            return Err("unreachable Veterinarian bag");
        }
        Ok(Self {
            sheep: b.sheep,
            boar: b.boar,
            cattle: b.cattle,
        })
    }
}
impl From<VeterinarianBag> for BagWire {
    fn from(b: VeterinarianBag) -> Self {
        Self {
            sheep: b.sheep,
            boar: b.boar,
            cattle: b.cattle,
        }
    }
}
impl VeterinarianBag {
    pub const fn initial() -> Self {
        Self {
            sheep: 4,
            boar: 3,
            cattle: 2,
        }
    }
    pub fn total(self) -> u32 {
        u32::from(self.sheep) + u32::from(self.boar) + u32::from(self.cattle)
    }
    fn animal(self, index: u32) -> Option<Good> {
        if index < u32::from(self.sheep) {
            Some(Good::Sheep)
        } else if index < u32::from(self.sheep) + u32::from(self.boar) {
            Some(Good::Boar)
        } else if index < self.total() {
            Some(Good::Cattle)
        } else {
            None
        }
    }
    pub(crate) fn apply_draw(
        &mut self,
        indices: &[u32],
    ) -> Result<([Good; 2], Option<Good>), RuleError> {
        let invalid = || RuleError::InvalidDecision("invalid Veterinarian bag draw".into());
        if indices.len() != 2 || indices[0] == indices[1] {
            return Err(invalid());
        }
        let drawn = [
            self.animal(indices[0]).ok_or_else(invalid)?,
            self.animal(indices[1]).ok_or_else(invalid)?,
        ];
        let kept = if drawn[0] == drawn[1] {
            match drawn[0] {
                Good::Sheep => self.sheep -= 1,
                Good::Boar => self.boar -= 1,
                Good::Cattle => self.cattle -= 1,
                _ => unreachable!(),
            };
            Some(drawn[0])
        } else {
            None
        };
        Ok((drawn, kept))
    }
}
impl Game {
    pub(crate) fn initialize_veterinarian(&mut self, source: RuleSource) {
        self.clear_expired_borrowed_goods();
        if source.card() == CardId::Veterinarian
            && self.state.card_table.rule_source_live(source)
            && !self
                .state
                .card_animal_states
                .iter()
                .any(|s| s.source == source)
        {
            self.state.card_animal_states.push(CardAnimalState {
                source,
                holding: card_animals::CardAnimalHolding::DrawBag {
                    bag: VeterinarianBag::initial(),
                },
            });
        }
    }
    pub(crate) fn draw_veterinarian(
        &mut self,
        player: usize,
        source: &AbilityReceiptSource,
    ) -> Result<([Good; 2], Option<Good>), RuleError> {
        let invalid =
            || RuleError::InvalidDecision("Veterinarian draw lost its source or bag".into());
        if source.card() != CardId::Veterinarian
            || source.source.user() != player
            || !self.ability_payment_active(player, source)
            || !self.state.card_table.rule_source_live(source.source)
        {
            return Err(invalid());
        }
        let holding = self
            .state
            .card_animal_states
            .iter_mut()
            .find(|s| s.source == source.source)
            .ok_or_else(invalid)?;
        let card_animals::CardAnimalHolding::DrawBag { bag } = &mut holding.holding else {
            return Err(invalid());
        };
        let indices = self.state.card_random.draw_indices(bag.total(), 2)?;
        let outcome = bag.apply_draw(&indices)?;
        self.undo = None;
        Ok(outcome)
    }
    pub(crate) fn queue_veterinarian_receipt(
        &mut self,
        player: usize,
        source: AbilityReceiptSource,
        animal: Good,
        draw: &OperationRef,
    ) -> Result<(), RuleError> {
        let receive = self.operation("goods-receive", Some(draw.event_id))?;
        let bundle_id = self.allocate_id()?;
        let goods = goods(&[(animal, 1)]);
        let mut steps = std::collections::VecDeque::new();
        Self::queue_operation(
            &mut steps,
            self.state.phase,
            self.state.round,
            &receive,
            Some(player),
            rounds::LifecycleEffect::ReceiveAbility {
                from: GoodsSource::GeneralStock,
                player,
                bundle_id,
                source: source.clone(),
                goods: goods.clone(),
            },
        );
        for step in &mut steps {
            step.event.subject = Some(rounds::LifecycleSubject::AbilityReceipt {
                bundle_id,
                source: source.clone(),
                from: GoodsSource::GeneralStock,
                goods: goods.clone(),
            });
        }
        let position = self
            .state
            .lifecycle
            .iter()
            .position(|s| s.event.operation != *draw)
            .unwrap_or(self.state.lifecycle.len());
        for (offset, step) in steps.into_iter().enumerate() {
            self.state.lifecycle.insert(position + offset, step);
        }
        Ok(())
    }
}
