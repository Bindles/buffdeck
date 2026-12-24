//! Board derived from the folder (tickets are files). Cache is optional, never required.
//!
//! Contract (ONE-KANBAN v4 §3, slice W1 — owner: FOLDER-1 card).

// The slice ships the full board contract; later cards call the rest.
#![allow(dead_code)]

use crate::folder::TicketFile;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TicketStage {
    Inbox,
    Grilling,
    Spec,
    Tickets,
    Building,
    Review,
    Done,
}

/// The 7 board columns, in order.
pub const COLUMNS: [TicketStage; 7] = [
    TicketStage::Inbox,
    TicketStage::Grilling,
    TicketStage::Spec,
    TicketStage::Tickets,
    TicketStage::Building,
    TicketStage::Review,
    TicketStage::Done,
];

impl TicketStage {
    pub fn as_str(self) -> &'static str {
        match self {
            TicketStage::Inbox => "inbox",
            TicketStage::Grilling => "grilling",
            TicketStage::Spec => "spec",
            TicketStage::Tickets => "tickets",
            TicketStage::Building => "building",
            TicketStage::Review => "review",
            TicketStage::Done => "done",
        }
    }

    pub fn parse(text: &str) -> Option<TicketStage> {
        match text.trim().to_ascii_lowercase().as_str() {
            "inbox" => Some(TicketStage::Inbox),
            "grilling" => Some(TicketStage::Grilling),
            "spec" => Some(TicketStage::Spec),
            "tickets" => Some(TicketStage::Tickets),
            "building" => Some(TicketStage::Building),
            "review" => Some(TicketStage::Review),
            "done" => Some(TicketStage::Done),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TicketStage::Inbox => "INBOX",
            TicketStage::Grilling => "GRILLING",
            TicketStage::Spec => "SPEC",
            TicketStage::Tickets => "TICKETS",
            TicketStage::Building => "BUILDING",
            TicketStage::Review => "REVIEW",
            TicketStage::Done => "DONE",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    pub tickets: Vec<TicketFile>,
    /// Ticket indices per column, in `COLUMNS` order.
    pub columns: [Vec<usize>; 7],
    /// Ticket indices that need the user (NEEDS YOU lane).
    pub needs_you: Vec<usize>,
}

/// A ticket needs the user when it is marked `needs_human`.
pub fn needs_you(t: &TicketFile) -> bool {
    t.needs_human
}

/// Rebuild the board from `docs/tickets/*.md` under `root`.
pub fn board_from_folder(root: &Path) -> Board {
    from_tickets(crate::folder::read_tickets(root))
}

pub(crate) fn from_tickets(tickets: Vec<TicketFile>) -> Board {
    let mut columns: [Vec<usize>; 7] = std::array::from_fn(|_| Vec::new());
    let mut needs = Vec::new();
    for (i, t) in tickets.iter().enumerate() {
        if let Some(ci) = COLUMNS.iter().position(|s| *s == t.stage) {
            columns[ci].push(i);
        }
        if needs_you(t) {
            needs.push(i);
        }
    }
    Board {
        tickets,
        columns,
        needs_you: needs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::{TicketFile, write_ticket};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-board-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ticket(id: &str, title: &str, stage: TicketStage, needs_human: bool) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: title.into(),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human,
        }
    }

    #[test]
    fn columns_constant_order() {
        assert_eq!(COLUMNS.len(), 7);
        assert_eq!(
            COLUMNS,
            [
                TicketStage::Inbox,
                TicketStage::Grilling,
                TicketStage::Spec,
                TicketStage::Tickets,
                TicketStage::Building,
                TicketStage::Review,
                TicketStage::Done
            ]
        );
        for (i, stage) in COLUMNS.iter().enumerate() {
            assert_eq!(TicketStage::parse(stage.as_str()), Some(*stage));
            assert_eq!(stage.label(), stage.as_str().to_ascii_uppercase());
            assert_eq!(COLUMNS.iter().position(|s| s == stage), Some(i));
        }
        assert_eq!(TicketStage::parse("nope"), None);
    }

    #[test]
    fn board_empty_folder() {
        let dir = temp_root("empty");
        let b = board_from_folder(&dir);
        assert!(b.tickets.is_empty());
        assert!(b.needs_you.is_empty());
        for col in &b.columns {
            assert!(col.is_empty());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn board_columns_and_needs_you() {
        let dir = temp_root("columns");
        write_ticket(
            &dir,
            &ticket("001", "Building one", TicketStage::Building, false),
        )
        .unwrap();
        write_ticket(
            &dir,
            &ticket("002", "Waiting on you", TicketStage::Review, true),
        )
        .unwrap();
        write_ticket(
            &dir,
            &ticket("003", "Inbox idea", TicketStage::Inbox, false),
        )
        .unwrap();
        let b = board_from_folder(&dir);
        assert_eq!(b.tickets.len(), 3);
        // Tickets are sorted by file path: 001 -> 0, 002 -> 1, 003 -> 2.
        assert_eq!(b.columns[0], vec![2]);
        assert_eq!(b.columns[4], vec![0]);
        assert_eq!(b.columns[5], vec![1]);
        assert!(b.columns[1].is_empty());
        assert!(b.columns[6].is_empty());
        assert_eq!(b.needs_you, vec![1]);
        assert!(needs_you(&b.tickets[1]));
        assert!(!needs_you(&b.tickets[0]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn board_ticket_order_and_indices() {
        let dir = temp_root("order");
        write_ticket(&dir, &ticket("002", "Second", TicketStage::Done, false)).unwrap();
        write_ticket(&dir, &ticket("001", "First", TicketStage::Building, true)).unwrap();
        let b = board_from_folder(&dir);
        let ids: Vec<&str> = b.tickets.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["001", "002"]);
        // Indices point into `tickets`, so each stage maps back to the right ticket.
        let bi = COLUMNS
            .iter()
            .position(|s| *s == TicketStage::Building)
            .unwrap();
        assert_eq!(b.columns[bi], vec![0]);
        assert_eq!(b.tickets[b.columns[bi][0]].id, "001");
        let di = COLUMNS
            .iter()
            .position(|s| *s == TicketStage::Done)
            .unwrap();
        assert_eq!(b.tickets[b.columns[di][0]].id, "002");
        assert_eq!(b.needs_you, vec![0]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn board_ignores_malformed_files() {
        let dir = temp_root("malformed");
        let tickets = dir.join("docs/tickets");
        fs::create_dir_all(&tickets).unwrap();
        fs::write(
            tickets.join("001-ok.md"),
            "---\nid: 001\ntitle: Good\nstage: grilling\n---\n",
        )
        .unwrap();
        fs::write(tickets.join("002-bad.md"), "garbage\n").unwrap();
        let b = board_from_folder(&dir);
        assert_eq!(b.tickets.len(), 1);
        let gi = COLUMNS
            .iter()
            .position(|s| *s == TicketStage::Grilling)
            .unwrap();
        assert_eq!(b.columns[gi], vec![0]);
        let total: usize = b.columns.iter().map(|c| c.len()).sum();
        assert_eq!(total, b.tickets.len());
        let _ = fs::remove_dir_all(&dir);
    }
}
