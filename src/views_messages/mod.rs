use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::control::ThreadRow;
use crate::theme::{hsa, hx, hxa, pal};
use crate::threads::{self, EntryKind, ThreadState};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

mod detail;
mod render;
mod rows;
mod state;

pub use state::MessagesUi;
