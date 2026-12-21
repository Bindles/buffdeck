//! `buffdeck-msg autonomy|night|goal ...`: autonomous mode, limits, night mode,
//! and goal commands.

mod goal;
mod limits;
mod night;
mod run;

#[allow(unused_imports)]
pub(super) use goal::{goal_cli, parse_autonomy_goal_args, parse_goal_template_save_args};
#[allow(unused_imports)]
pub(super) use limits::parse_autonomy_limits_args;
#[allow(unused_imports)]
pub(super) use night::{night_cli, night_status_lines};
pub(super) use run::autonomy_cli;
