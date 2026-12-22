# Reasoning effort: is changing it by step worth the cost?

Status: research note for ONE v4 (2026-12-22). Question from the user: could
the team change reasoning effort by step — medium for navigating code, max
for implementing — so it is more efficient overall and not just more tokens?
"Only implement it if it's worth the cost." Decision D17: **one small static
step map, gated by a spike; no per-turn effort machinery.**

## What the evidence says

| Finding | Evidence |
| --- | --- |
| **Max effort is not insurance.** In 820 coding-agent runs, max was worst or tied-worst for 5 of 7 models (often by timing out) and cost 1.6×–13.9× the cheapest effort that solved within one task of the best. In 63 paired comparisons, a lower effort was never significantly worse than a higher one. | OptiFlume, "Coding agent benchmark: 820 runs on models and effort" (2026-11-03): <https://optiflume.ai/learn/model-benchmark-study> |
| **Lower effort cuts cost far more than score.** e.g. GPT-6 Astra low vs max: 88% of score for 18% of cost; Grok 4.7: 86% for 16%. | Vals AI, "How Much Does Reasoning Effort Affect Score and Cost?" (2026-11-03): <https://www.vals.ai/research/reasoning-effort> |
| **High → medium saved 17–40% in production.** The same study measured per-turn effort re-picking and stepping simple prompts down to a cheaper model; both were **turned off** (no gain). | "Where the Tokens Go: Decision Models and Harness Optimizations in a Production Coding Agent" (arXiv 2612.11850): <https://arxiv.org/html/2612.11850> |
| **Laddering pays: start lower, retry higher on failure.** Naïve laddering matched or improved success over fixed top effort and cut cost 15.5% on SWE-Bench Pro (25.3% AIME, 41.5% GPQA), including the retry cost. | "What Effort Level Should I Choose? On the Economics of Reasoning Effort in LLM Agents" (arXiv 2610.34491): <https://arxiv.org/html/2610.34491> |
| **High can be the sweet spot for implementation quality**, but xhigh cost 3.7× low and regressed on tests. Low/medium tied on tests but produced weaker patches. | GPT-5.5 Codex reasoning curve (2026-05-07): <https://www.stet.sh/blog/gpt-55-codex-graphql-reasoning-curve> |
| **Low vs max is often a tie on coding tasks** at ~half the cost (DeepSeek V4.1 Flash: 52.1 vs 52.5 score, $0.09 vs $0.17 per task). | Stet leaderboard, reasoning effort compare (2026-12-15): <https://www.stet.sh/leaderboard/compare/reasoning-effort> |
| **Extra effort helps only on hard tasks; often it just adds cost** without a success gain. | "Prompt-Induced Waste in Coding Agents" (arXiv 2608.01347): <https://arxiv.org/html/2608.01347> |
| **Agent teams cost 1.8–5.1× a single agent**, with one statistically significant score gain across four cases → a companion must do a distinct job (review, prep, failover), not duplicate work. | Vals AI, "Do Agent Teams Pay Off?" (2026-10-09): <https://www.vals.ai/research/multi-agent-vibe-bench> |

## What this means for BuffDeck

1. **Medium is the default** for everything: reading, navigating code,
   grilling, planning, reviewing. It keeps ~85–100% of quality at a fraction
   of the cost. Never default to max.
2. **High is for writing code**: the `Implement` step and the first retry
   after a failed check. High was the practical quality sweet spot for code
   patches in the GPT-5.5 curve, and one retry at high is cheaper than always
   running high.
3. **Ladder, do not pre-pick**: start medium; after a failed check raise one
   level (medium → high → max, at most 2 steps per ticket). That is the
   laddering result, and it needs no guessing about task difficulty.
4. **No per-turn re-picking, no prompt-level cheap-model downgrade**: the
   production study measured both and turned them off. The map depends only
   on the step and the attempt count.
5. **Only where the engine exposes effort**: provider CLIs and API models
   that take an effort flag. The official freecode and Freebuff CLIs keep
   their own effort defaults; BuffDeck does not type effort commands for
   them.
6. **Cost gate**: `SPIKE-EFFORT` runs on our own logs and 10 real tickets
   (tokens per solved ticket, success rate). `EFFORT-1` ships only if it
   shows at least 15% lower cost per solved ticket with no drop in success.
   Otherwise we report "not worth the cost" and build nothing.

## Planned shape (if the gate passes)

```rust
// src/effort.rs (extend the existing effort policy; EFFORT-1, after SPIKE-EFFORT)
pub enum EffortLevel { Low, Medium, High, Max }   // never default Max
pub fn effort_for(step: StepKind, attempt: u8) -> EffortLevel;
//   Implement + attempt >= 1 -> High; attempt >= 3 -> Max (one escalation);
//   every other step -> Medium (attempt >= 3 escalates to High)
```

`Settings.adaptive_reasoning: bool` (default OFF). No new screen: TEAM shows
the effort used on the current ticket's card, and the switch sits under
Crew & factories. If the gate fails, none of this code is written.
