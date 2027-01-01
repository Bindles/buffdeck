# finish fixtures (wave D, card D3)

Synthetic, isolated fixture builders live in `src/finish/fixtures.rs` (Rust, `#[cfg(test)]` only). They use fixed UTC base time `2027-01-15T08:00:00Z`, made-up PCs (`asus`, `aw`, `legion`), projects (`buffdeck`, `flock`), tickets `t1`/`t2`/`t3`/`t9` and revisions `r1`. No real credentials, chat ids, paths or network calls.

## Scenarios

- `single_pc()`: one PC, two projects, one accepted outcome. 90 work minutes.
- `three_pc()`: three PCs, 100 PC-minutes, three outcomes; per-PC and per-project totals kept.
- `offline_scenario()`: AW offline 20 minutes between observed work; offline and unobserved time never counted as work.
- `no_consent_scenario()`: a reported completion with no work evidence; work is zero and coverage stays unobserved.
- `quota_scenario()`: valid 3-sample burn (10 units/hour, 12 hours left) and an invalid 2-sample period (forecast hidden).
- `review_mismatch_scenario()`: accepted ticket with two reported completions and a reopen.
- `localization_scenario()`: CJK, RTL and a 260-character summary with a control character; redaction keeps scripts, strips control characters, caps at 200 characters.
- `replay_scenario()`: the single-PC events arrive twice; replay stores each event once and totals stay at 90 minutes and one outcome.

## How to run

```
cargo test --bin buffdeck finish::
```

The tests assert the BUFFDECK-FINISH section 5 worked example (80 PC-minutes, A 30+30 across two projects, B 20, B missing time unknown), DST boundaries, midnight splits, quota forecasts and review mismatch.
