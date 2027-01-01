/// State (field 3) and start time (field 22) of `pid` from `/proc/<pid>/stat`.
pub(crate) fn proc_stat(pid: u32) -> Option<(char, u64)> {
    let text = std::fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    // The command name can contain spaces and ')': split after the last ')'.
    let (_, rest) = text.rsplit_once(')')?;
    let mut it = rest.split_whitespace();
    let state = it.next()?.chars().next()?;
    // After the state (field 3) come fields 4..; starttime is field 22 = index 19.
    let ticks = it.nth(18)?.parse::<u64>().ok()?;
    Some((state, ticks))
}
