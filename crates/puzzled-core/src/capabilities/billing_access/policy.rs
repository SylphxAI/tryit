//! Tryit Plus access policy.
//!
//! - Every player picks up to [`DAILY_FREE_PICKS`] games each product day and
//!   plays them free, guests included. A picked game stays open all day.
//! - A further game that day, and every past day, needs Tryit Plus: an own
//!   subscription, a pass, or a place in a family plan, as Sylphx Money answers.
//! - While sales are closed (Money not configured, or its catalogue sells no
//!   plan) nothing can be bought, so nothing is locked.

/// Games a player may choose to play free on one product day.
pub const DAILY_FREE_PICKS: u32 = 3;

/// May this game be played as one of today's free picks: already chosen
/// today, or a pick is still left.
#[must_use]
pub fn free_pick_open(already_picked: bool, picked_today: u32) -> bool {
    already_picked || picked_today < DAILY_FREE_PICKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fourth_new_game_is_not_a_free_pick_but_a_chosen_one_stays() {
        assert!(free_pick_open(false, 0));
        assert!(free_pick_open(false, 2));
        assert!(!free_pick_open(false, DAILY_FREE_PICKS));
        assert!(free_pick_open(true, DAILY_FREE_PICKS));
        // A guest and an account merged on sign-in can hold more than three.
        assert!(free_pick_open(true, DAILY_FREE_PICKS + 2));
        assert!(!free_pick_open(false, DAILY_FREE_PICKS + 2));
    }
}
