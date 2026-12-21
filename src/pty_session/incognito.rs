use crate::config::MAX_CHAT_TABS;

/// BuffDeck-only marks for tabs that run as incognito chats. Kept in memory
/// only: never saved, never restored, and cleared when the tab closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IncognitoTabs {
    mask: u16,
}

impl IncognitoTabs {
    pub fn mark(&mut self, slot: usize) {
        if slot < MAX_CHAT_TABS {
            self.mask |= 1 << slot;
        }
    }

    pub fn clear(&mut self, slot: usize) {
        if slot < MAX_CHAT_TABS {
            self.mask &= !(1 << slot);
        }
    }

    pub fn is_set(&self, slot: usize) -> bool {
        slot < MAX_CHAT_TABS && (self.mask & (1 << slot)) != 0
    }

    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub fn any(&self) -> bool {
        self.mask != 0
    }

    pub fn slots(&self) -> impl Iterator<Item = usize> + '_ {
        (0..MAX_CHAT_TABS).filter(|slot| self.is_set(*slot))
    }
}
