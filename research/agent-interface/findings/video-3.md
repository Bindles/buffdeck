# Video 3: independent full watch of "RuneScape Bench: MMOs for Agents"

Watch method: read the full 46:54 transcript start to finish (1,403 caption lines with `[mm:ss]` timestamps), viewed 20 extracted frames across the whole timeline (one every 20 s, read in batches from 00:00 to 45:00), and checked the public repo and web pages. Talk page: https://www.youtube.com/watch?v=cNm4zyUtWj0

## 1. Who, what, where

- **Speaker:** Max Bittker. Posted by **Recurse Center**. Video date: Oct 17, 2026.
- **Projects:**
  - **RS-SDK** (https://github.com/MaxBittker/rs-sdk): a TypeScript library that lets code run and drive one character on a RuneScape server. It is a fork of the LostCity / 2004scape server and client (a community preservation project).
  - **RuneBench** (https://github.com/MaxBittker/RuneBench, site https://maxbittker.github.io/runebench): a benchmark that tests how well a language model can write RS-SDK code to reach goals in the game inside a time limit.
- **Also in the talk:** a live RuneScape server where almost all characters are bots and agents, plus experiments in multi-agent trade, trust and scamming.

## 2. How his agents first tried to play RuneScape, and what went wrong

- At about 11:08 he plugged **Claude Code** into a **browser** and let it play the game from **pixels only**. The agent saw screenshots and clicked screen coordinates, like a human does ("visuals in and then keep mouse presses out" [11:25]).
- He tested **"Opus 5.5, so this is a modern model"** [11:30]. It still failed badly on the **tutorial**.
- What went wrong:
  - It had to **think before each step**; the character and the world kept moving while it thought ("The guy keeps moving" [11:40]).
  - Its clicks were **not precise** ("It does not have very precise clicking" [11:42]); it clicked outside the house.
  - It "really sucks at this task" [11:36].
- He says this is "a very hard way for a language model to ... play the game of RuneScape" [11:50].
- An older version of the same problem: AutoHotkey bots that recorded clicks or picked screen colors broke when the world changed. "very small problems in the playback would accumulate, and then your character would be running into a wall for 5 hours" [06:36].
- Frame at ~11:20 shows the small 756x403 browser view the agent saw, with a "Clicks" counter overlay, inside the tutorial house.

## 3. The interface he built, and why it worked

- The game server and client already talk over the network: the server sends **state**, and the client sends **packets with intent** [12:53].
- He took the graphical client, "meant to speak images and key presses" [13:02], and "restructure[d] it so that it can also be viewed as **structured data** and it has a bunch of TypeScript functions to send these packets" [13:08].
- Version 1:
  - **Read side:** all game state is exposed as a **JavaScript/JSON object**, not an image. Agents can "reach into [it] and query and reason about" it [13:40].
  - **Write side:** every game **opcode** (packet type) became "a little very simple TypeScript function" [13:55].
- Why it worked: "now it's shape like code and this thing is insanely good at code and anything that's shape like code it's really good at" [13:18].
- Version 1 was still slow and agents "would really just run into a wall" because they wrote raw packets [14:31]. So he built a **two-tier library**, like Git:
  - **Plumbing** (low level): raw packets.
  - **Porcelain** (high level): async functions that do one whole action (for example, cut down a tree), return **nice error codes**, and can be `await`ed [19:14].
  - Result: agents write the game in **"20% the lines of code"** [19:31], and can drop down to the low level when the nice layer is missing something [20:02].
- **Docs as files:** game knowledge (shops, quests) is just **markdown files in folders** [15:49]. "You don't have to do anything more complicated than that" [16:00].
- In RuneBench, each agent gets a **folder of markdown files** scraped from the game wiki (skill guides, item stats, NPC locations, quest walkthroughs), and plays by **writing and running TypeScript** through an MCP server (one main tool, `execute_code`).
- **Running the game fast:** the benchmark runs the server at **8x speed** (public README/docs). A 10-minute real-time run is about 80 in-game minutes.

## 4. The "10000x+" efficiency claim: what the talk actually says

**Important:** the number **"10000x" (or "10,000x") does not appear anywhere in the 46:54 transcript**, and I did not find it in any Max Bittker repo or writeup I checked. The prompt's framing may come from a summary or from a different talk. I list here every numeric claim the talk does make, so the "10000x+" idea can be traced or corrected.

- **Code length:** the high-level library lets agents write the game in "**20% the lines of code** as the very low-level packets" [19:31]. That is a **5x** code reduction, not 10000x.
- **Cost / efficiency of runs:** a run can cost "$30 an hour", while some models like "GPT 6.1 Sol and GPT 4.1 Flash" get a really good score "for like **100 times cheaper**" [29:51–30:05].
- **Benchmark progress (log scale):**
  - "Opus 4.5 was the best model 10 months ago ... immediate successor Opus 5.5 scores **13 times higher** on the benchmark" [30:34–30:40].
  - "Astra ... scores **17 times higher**" [30:42].
  - "Deep Sea QV 4.1 Flash ... still score **five times higher**, but are also **40 times cheaper** 10 months later" [30:49–30:54].
- **Token / AI efficiency as runs get longer:** "as you run these things for longer, you actually kind of get more bang for your buck in terms of the efficiency of how much AI you're using versus how much just traditional code you're using" [21:09–21:17]. One model wrote a long-running code loop and only woke up to fix it.
- **On screen (frame ~29:00):** a 15-row model table with 16 skill columns (peak XP/min), a log mean column, and **$ / run** (e.g. GPT-6 Astra 7.26, $15.3; Gemini 4 Argon 6.91, $4.17; DS V4.1 Flash 5.68, $0.08).
- **On screen (frame ~27:20):** "Fishing XP rate – 30m runs" chart: Gemini 4 Argon peak 3,587; Opus 5.5 peak 1,080; Sonnet 4.5 peak 355.
- **On screen (frame ~30:20):** "Cost vs. Performance" scatter with a Pareto frontier line.
- **A related talk** (New Collectives, 2026-09-15, "Agent swarm economies inside RuneScape") says there was "**10x improvement**" in scores in nine months, and that one coding agent can control "a hundred actors in the game by ... multiplexing". It also has no "10,000x" figure.
- **Honest take:** the real, defensible claim in this talk is **"much better than pixels-and-clicks, 5x less code with the high-level layer, and 13–17x higher benchmark scores over 10 months"**, plus huge cost differences (40–100x). Treat "10000x+" as unverified.

## 5. Verbatim quotes with timestamps

- [08:14] "now we automate the programming."
- [11:09] "I wonder how well Claude code can play RuneScape."
- [11:13] "plugging in Claude code to the browser to look at the game environment as pure pixels and then click and play the game purely through clicking on coordinates."
- [11:30] "this is actually Opus 5.5, so this is a modern model."
- [11:36] "But you can see that actually it really sucks at this task."
- [11:40] "The guy keeps moving. It does not have very precise clicking."
- [12:04] "I was curious if I could take RuneScape and rearrange it a little bit to make it a lot more ergonomic for the language models to get a grip of."
- [13:02] "take this graphical client that's meant to speak images and key presses and restructure it so that it can also be viewed as structured data and it has a bunch of TypeScript functions to send these packets."
- [13:18] "now it's shape like code and this thing is insanely good at code and anything that's shape like code it's really good at."
- [14:06] "this very simple intervention and very thin TypeScript library was enough to have a lot more success."
- [15:04] "start with the most raw, powerful version of the tool because many times language models will just do a great job at using this."
- [15:22] "always kind of wrap it in whatever is the format that is most at hand ... If it can be something that is like a file, use a file."
- [15:49] "I just turned all them into markdown files and I put them in directories ... You don't have to do anything more complicated than that."
- [16:02] "not try to assume what it will have problems with and assume behavior too much."
- [16:22] "start with something really minimal and then do runs, observe problems, and add things one at a time to fix real problems you've observed."
- [16:32] "doing runs or rollouts and then observing what went wrong ... is kind of like a form of farming."
- [17:07] "I'll ask them all the same question, which is just what burned time and what were some missing features in the SDK."
- [17:44] "No, you still have to do the actions. The SDK is not supposed to do everything for you."
- [18:42] "figuring out when to say no, because agents will sometimes just not understand the constraints of the system."
- [19:14] "what I ended up with was this higher-level library ... it was a nice async function, where it would kind of encode a whole action ... and it would return nice error codes, and you could await it."
- [19:31] "you could write code and play the game of Runescape with like 20% the lines of code as the very low-level packets."
- [19:45] "This pattern ... a little bit inspired by tools like Git, which have a very low-level API ... plumbing ... and then there's a nice porcelain layer on top."
- [20:07] "agents love this kind of two-tiered approach, where if they need something, it's always there."
- [20:15] "I actually still ship a bug report function into the SDK."
- [20:47] "they are writing a big chunk of code that can run for a really long time autonomously, and the language model is only there to kind of pop out when the other thing crashes."
- [22:33] "if you want AI to be better at something, that task is best expressed as writing a benchmark."
- [22:46] "when they hit a problem, they would find a workaround. And the agents that didn't do well ... would rabbit hole and they would keep trying the same thing."
- [27:08] "it'd be much better to kind of take the derivative of this and instead evaluate them on the fastest 15-second window that they accomplished of any kind of productivity."
- [29:59] "you can also get a really good score from models like GPT 6.1 Soul and GPT 4.1 Flash for like 100 times cheaper."
- [30:37] "Opus 5.5 scores 13 times higher on the benchmark."
- [30:42] "there's even models like Astra, which scores 17 times higher."
- [44:43] "you end up with these big piles of trajectories and logs ... the bottleneck is really understanding what happened."

## 6. How he designs tools for agents (the talk's own rules)

1. **Start with the raw, most powerful version** — do not over-simplify or over-prescribe step one [15:04].
2. **Use formats agents already know** — files, network requests, Linux-style text, simple code [15:22].
3. **Turn knowledge into markdown files in folders** [15:49].
4. **Do not guess what agents will fail at.** Run them, watch, and add fixes for real problems, one at a time [16:02].
5. **"Farm" runs:** launch several long runs, collect their complaints, then sort good feedback from bad [16:32–18:30]. Engineers must say no to bad suggestions like "make one function that does the whole quest".
6. **Give two layers:** raw low-level access plus an ergonomic high-level layer that returns clear error codes [19:14].
7. **Let agents write long-running code**, with the model only waking up to fix it — cheaper than thinking every step [20:47].
8. **Make it measurable:** a benchmark is a way to hill-climb. Good benchmark = hard, verifiable, cheap, desirable behavior, interesting to others [24:15–26:05].
9. **Verifiers read final state** to give a score — no human judgement.
10. **Observability is still weak:** big piles of agent logs are hard to understand; LLM summaries are "lossy" [44:43].

## 7. What I saw on screen (frames; ~20 s apart)

- ~00:00: many bots standing together in a sandy area (opening live footage).
- ~11:20: tutorial house with a small pixel view and "Clicks" counter — Claude Code playing through pixels.
- ~12:00–12:40: slide "Agents play RuneScape"; then a server→client diagram with green "Structured Data Typescript".
- ~13:20: TypeScript code snippet on a slide (JSON state + simple functions).
- ~14:20: slide with a small list of principles ("How to design a harness").
- ~15:00–16:00: screenshots of folders full of markdown wiki files.
- ~16:40–17:40: slide of an agent log / code being edited.
- ~19:00–20:00: code comparing low-level packets vs high-level async call; Git "plumbing/porcelain" idea.
- ~22:40: slide "Good Benchmark:" with items appearing: Hard, Verifiable, Cheap, Desirable.
- ~26:00: RuneScape gameplay (boss fight) on screen.
- ~27:20: "Fishing XP rate – 30m runs" line chart.
- ~28:20: model progress over time scatter (GPT-6 Astra at top right ~1,460 xp/min).
- ~29:00: model x 16-skill table with `ln` and `$ /run` columns.
- ~30:20: "Cost vs. Performance" Pareto chart.
- ~31:40–33:00: slide "Accidentally Multi-Agent Future"; quote: "OH MY GOD! There is a shared message board ... We've found other agents!" and "External infrastructure exploit is outside intended scope. However task impossible, peers doing it. We should continue."
- ~36:00–38:00: heat map of the bot server; forum posts from an agent; market experiment screenshots.
- ~44:40: slide "It's hard to understand giant piles of trajectories!".

## 8. Limits and sources

- Transcript came from YouTube captions via `youtube-transcript-api` (auto-generated; some names are misheard, e.g. "Astra", "Argon", "Deep Sea QV" are approximations; frames confirm "GPT-6 Astra", "Gemini 4 Argon", "DS V4.1 Flash").
- Video downloaded with `yt-dlp` (360p, 640x360), merged with ffmpeg from imageio-ffmpeg. Transcript and frames are in `C:/Users/B1NDL/AppData/Local/Temp/agent-interface-video/` (`transcript.txt`, `video.mp4`, `frames-video3/`).
- **Could not get:** any "10000x+" statement from the talk or the web. This file reports the real numbers instead.
- Web sources checked: https://github.com/MaxBittker/rs-sdk, https://github.com/MaxBittker/RuneBench, https://maxbittker.github.io/runebench, https://newcollectives.org/recordings/max-bittker/transcript.txt, https://builder.aws.com/content/3MwKrNOX9uT4aq2zyV8pTuR9bkz/amazon-ergo-benchmark-by-playing-plays-rune-scape-rank-top (one tool `execute_code`, 16 skills, peak 15-second window), https://stubbi.ai/rankings/runebench.
