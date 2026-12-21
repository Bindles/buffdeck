/// Parse `autonomy limits` options: `--parallel 1..4` and `--daily 1..999`.
pub(in crate::msg_cli) fn parse_autonomy_limits_args(
    args: &[String],
) -> Result<(Option<u32>, Option<u32>), String> {
    let mut par: Option<u32> = None;
    let mut daily: Option<u32> = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].trim();
        let (key, val_opt) = match arg.split_once('=') {
            Some((k, v)) => (k, Some(v.trim().to_string())),
            None => (arg, None),
        };
        let target = match key.to_ascii_lowercase().as_str() {
            "--parallel" | "-p" | "--max-parallel" | "--workers" => "parallel",
            "--daily" | "-d" | "--daily-cap" | "--cap" => "daily",
            _ => {
                return Err(format!(
                    "unknown limits option '{}' (use --parallel 1..4 or --daily 1..999)",
                    arg
                ));
            }
        };
        let val = match val_opt {
            Some(v) => v,
            None => {
                i += 1;
                args.get(i)
                    .map(|s| s.trim().to_string())
                    .ok_or_else(|| format!("{} needs a number", key))?
            }
        };
        let n: u32 = val
            .parse()
            .map_err(|_| format!("{} must be a number", key))?;
        if target == "parallel" {
            if !(1..=4).contains(&n) {
                return Err("parallel limit must be 1 to 4".into());
            }
            par = Some(n);
        } else {
            if !(1..=999).contains(&n) {
                return Err("daily dispatch cap must be 1 to 999".into());
            }
            daily = Some(n);
        }
        i += 1;
    }
    if par.is_none() && daily.is_none() {
        return Err(
            "usage: buffdeck-msg autonomy limits [--parallel 1..4] [--daily 1..999]".into(),
        );
    }
    Ok((par, daily))
}
