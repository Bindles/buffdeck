# Video-2 findings: RuneScape Bench: MMOs for Agents (independent full watch)

Card: video-2 (independent second watch of the whole talk). Research only.

## How I watched

- Read the full transcript with timestamps: `C:/Users/B1NDL/AppData/Local/Temp/agent-interface-video/transcript.txt` (1403 lines, 00:00 to 46:53), line 1 to end.
- Downloaded video file: `C:/Users/B1NDL/AppData/Local/Temp/agent-interface-video/video.mp4` (640x360, 46:54).
- Extracted 188 frames (one every 15 seconds) into `.../frames-video2/`, ran OCR (Tesseract) over all 188, and looked at 20 key frames with my eyes.
- Web check: YouTube page title, Recurse Center event page, MaxBittker/rs-sdk and MaxBittker/RuneBench READMEs, maxbittker.github.io/runebench.

## 1. Author and project

- **Speaker:** Max Bittker. Game designer, founding member of Websim (Sandspiel, Orb.farm), teaches at NYU ITP. 2016 Recurse Center alum.
- **Event:** Recurse Center "Localhost" series, New York, October 2026. Title slide: "Runescape Bench / Localhost [8] Recurse Center October 2026 Max Bittker" (frame f_001, ~00:07).
- **Upload:** YouTube, Recurse Center channel, 2026-10-17, https://www.youtube.com/watch?v=cNm4zyUtWj0. Talk length 46:54 including about 8 minutes of audience/announcement at the end (no separate Q+A in the recording).
- **GitHub:** https://github.com/MaxBittker/rs-sdk , https://github.com/MaxBittker/RuneBench , results site https://maxbittker.github.io/runebench/
- **Projects named in the talk:**
  1. **RS-SDK** - a TypeScript library that lets any code run and drive one character inside a RuneScape world. It runs on the open-source fan server **Lost City 2004scape** (not the real/paid RuneScape, so no ban risk).
  2. **RuneBench** - a benchmark that tests how well a language model writes RS-SDK code to reach goals in a limited time.
  3. **Agent economies / multi-agent experiments** - the bot-only server and a "Sandbox Economy" market test.

## 2. How his agents first tried to play RuneScape in a browser, and what went wrong

Around 11:00-12:00 he shows a screen recording of **Claude Code with a browser** playing the RuneScape tutorial the way a human does: pixels in, mouse clicks out.

- It plays "purely through clicking on coordinates. The way a human plays, visuals in and then keep mouse presses out" [11:25].
- He says the model shown is **"Opus 5.5, so this is a modern model. This is not from a year ago. This is cutting edge"** [11:30].
- **"But you can see that actually it really sucks at this task"** [11:36].
- Three failure causes he names:
  1. **Slow thinking loop:** "it has to think before each step. The guy keeps moving" [11:38]. The tutorial NPC keeps walking while the model thinks.
  2. **Imprecise clicking:** "It does not have very precise clicking ... sometimes clicks outside the house" [11:42-11:48].
  3. **Camera drift:** on-screen text in the demo frames (f_047, f_048, ~11:37-11:52): "Camera keeps drifting between my screenshot and click. Checking whether it settles." and "Still chasing the wandering tutorial guide - screenshot-to-click latency keeps making me miss. Trying again." The Claude Code notes also say the original client has deliberate camera drift ("anticheat" jitter), so it "just need[s] to be quicker."
- His verdict: "this is a very hard way for a language model to and even ... coding agent to play the game of RuneScape" [11:50-11:57].
- Earlier in the talk (05:30-07:30) he tells his own childhood botting story: AutoHotkey recorded clicks (macro playback) and then color-picking bots. Macro playback drifted and "your character would be running into a wall for 5 hours" [06:42]; color bots could be lured by wearing the same color [07:16]. That is the same lesson at a smaller scale: blind replay/pixels break; a real interface is needed.

## 3. The interface he built, and why it worked

- **The move:** "take RuneScape and rearrange it a little bit to make it a lot more ergonomic for the language models to get a grip of" [12:04-12:11].
- The server and client already speak a network protocol: "sending state and then sending packets with intent" [12:55].
- **Version 1 (thin/raw):** He took the graphical client and made the same state readable as **structured data (JSON objects)** and turned each game opcode/packet into a **small TypeScript function**.
  - "this works really great because now it's shaped like code and this thing is insanely good at code and anything that's shaped like code it's really good at" [13:14-13:21].
  - Slide f_055 (~13:37): the agent asks `getState()` and gets `state.player { name, combatLevel, x, z, worldX, worldZ, health, ... skills: Array<number>, inventory: ... }`.
  - Slide f_056 (~13:52): the list of opcodes (`IF_BUTTON1`, `IF_BUTTON2`, ... `WALK`, `MOVE_OPCLICK`, ...) turned into functions like `bot.walkTo(x, z)` / `inventoryInteractLoc(...)`.
- **Why it worked, in his words:** "just this very simple intervention and very thin TypeScript library was enough to have a lot more success" [14:08]. It worked, but models were "very slow" and still "run into a wall" because they were working at raw packet level [14:26-14:35]. So he wanted "a much more ergonomic harness ... as expressive as possible ... without doing too much for it ... keeping the game interesting and challenging, but for the game reasons, not because of the format" [14:37-14:50].
- **Version 2 (higher-level "porcelain" layer):** "a nice async function, where it would kind of encode a whole action, like trying to cut down a tree, and it would return nice error codes, and you could await it" [19:14-19:28].
  - Slide f_080/f_081 (~19:52-20:07): `await bot.chopTree(/*trees/i); // logs in inventory`, with typed options (`target?: NearbyLoc | string | RegExp`, `logs?: InventoryItem { id: number, name: string, count: number }`, `optionsWithIndex`) and `returns: Promise<ChefResult>` with `message: string`, `ok`, etc.
  - Result: "you could write code and play the game of Runescape with like 20% the lines of code as the very low-level packets" [19:30-19:36]. "your language model could spend more time thinking about the interesting part of the game, which was problem-solving" [19:36-19:42].
- **Two tiers kept on purpose (the Git analogy):** "This pattern ... inspired by tools like Git, which have a very low-level API. In Git, they call it the plumbing ... And then there's a nice porcelain layer on top ... And what's really nice is that you have both. And so, if you ever are missing something in the nice layer, or there's a bug in the nice layer, you can drop down and use the lower level. And agents love this kind of two-tiered approach, where if they need something, it's always there" [19:47-20:13].
- **Self-report built in:** "I actually still ship a bug report function into the SDK ... their agent can still report back and give feedback on things that are hard to use. And this catches real bugs sometimes" [20:15-20:28]. Slide f_082: `sdk.bugReport()` - "When the SDK has a bug or rough edge, first find a workaround, then file a report. After filing the bug, keep working on your goal!"
- **Game knowledge as plain files:** "when I wanted to give the language models access to a bunch of game knowledge ... I just turned all them into markdown files and I put them in directories, and it can work with this great. You don't have to do anything more complicated than that" [15:48-16:00].
- **Agents mostly write long-running code, not one call at a time:** "tasks end up looking more like this, where actually they are writing a big chunk of code that can run for a really long time autonomously, and the language model is only there to kind of pop out when the other thing crashes ... maybe ... I have this loop that can go catch fish, so I'm going to run it for 20 minutes, and then I'll check and I'll make some tweaks and I'll run it again" [20:45-21:07]. "as you run these things for longer, you actually kind of get more bang for your buck in terms of the efficiency of how much AI you're using versus how much just traditional code you're using" [21:09-21:17].
  - Example: Gemini working 30 minutes on fletching, mostly editing the same code loop (slide ~21:19-21:36).
  - Extreme case: a swarm of agents controlled by one JavaScript file, with one language model on the outside that runs once a day to observe and patch it [21:42-21:56].

## 4. The "10000x+ efficiency" claim: what the talk really says

**Important finding: the number "10000x" (or "10,000x") is NOT in the video.** I searched the full transcript and the OCR of all 188 frames for "10,000", "10000", "10k", "x faster", "times faster". There is no such claim in this talk. The talk has no single "efficiency multiplier" headline for the interface either. The numbers it does give are:

- **~5x fewer lines of code** from the porcelain layer: "20% the lines of code as the very low-level packets" [19:30-19:33].
- **20 minutes per code run** as an example of an agent writing one loop and letting it run: "run it for 20 minutes" [21:04].
- **Model progress on RuneBench, measured against Opus 4.5** (slide f_125, ~31:07, "RuneBench: 10 months of progress since Opus 4.5"):
  - Frame text (f_125): GPT-6 Astra "17x higher score, 4.6x the price"; Opus 5.5 "13x higher score, same price"; DS V4.1 Flash "5.0x higher score, 40x cheaper".
  - Spoken: "Opus 4.5 was the best model 10 months ago ... immediate successor Opus 5.5 scores 13 times higher ... Astra scores 17 times higher ... Deep Sea QV 4.1 Flash ... still score five times higher, but are also 40 times cheaper 10 months later" [30:32-30:54].
  - He notes the y-axis is a **log** of score, so a 0.3 jump is still a big multiplicative jump [28:40-28:48].
  - Cost point: some models cost "like $30 an hour" while GPT-6.1 Sol / GPT-4.1 Flash get a good score "for like 100 times cheaper" [29:53-30:05]. (The model names are auto-transcribed and may be slightly off; slide text in f_121/f_125 shows GPT-6 Astra, Gemini 4 Argon, GPT-6.1 Sol, DS V4.1 Flash, GLM 5.3 Flash, Opus 4.5/5.5.)
- **Benchmark score definition:** "instead evaluate them on the fastest 15-second window that they accomplished of any kind of productivity" [27:10-27:17] - the peak XP rate (scored on a peak rate, not total XP). Slide f_111 (~27:37): "Fishing XP rate - 30m runs, solid = XP rate (15 s windows), dashed = running peak (the score)". Opus 5.5 peak 1,080 vs Sonnet 4.5 peak 355 on that chart (about 3x).
- **Benchmark task setup from the README (web, not spoken):** each task runs in Docker with the game server at **8x speed**; agents write and run TypeScript snippets; wiki notes as markdown files.

So the "10000x+ efficiency" idea that Nick remembers is not supported by this recording. It may come from a different talk (there is an earlier Max Bittker talk "Agent swarm economies inside RuneScape", New Collectives, 2026-09-15) or an X post. Do not quote "10000x" as coming from this video. The talk's real efficiency story is: **an agent-shaped interface cut code volume to ~20%, let models write long-running loops, and the models' own score rose 13x-17x in 10 months.**

## 5. Quotes with timestamps

1. [11:25] "purely through clicking on coordinates. The way a human plays, visuals in and then keep mouse presses out."
2. [11:30] "this is actually Opus 5.5, so this is a modern model. This is not from a year ago. This is cutting edge."
3. [11:36] "But you can see that actually it really sucks at this task."
4. [11:38] "it has to think before each step. The guy keeps moving. It does not have very precise clicking"
5. [12:04] "I was curious if I could take RuneScape and rearrange it a little bit to make it a lot more ergonomic for the language models to get a grip of."
6. [13:14] "this works really great because now it's shaped like code and this thing is insanely good at code and anything that's shaped like code it's really good at."
7. [14:08] "just this very simple intervention and very thin TypeScript library was enough to have a lot more success"
8. [14:40] "make it as expressive as possible for the language model to write code and play the game really easily without doing too much for it ... keeping the game interesting and challenging, but for the game reasons, not because of the format."
9. [15:04] "start with the most raw, powerful version of the tool because many times language models will just do a great job at using this ... And so, sometimes step one is the only step."
10. [15:23] "always kind of wrap it in whatever is the format that is most at hand ... if it can be something that is like a file, use a file. If it can be a network request, use a network request. Models just know these things like the back of their hand"
11. [15:48] "I just turned all them into markdown files and I put them in directories, and it can work with this great. You don't have to do anything more complicated than that."
12. [16:02] "not try to assume what it will have problems with ... agents are really wonderful in that you can run them as much as you want whenever you want ... start with something really minimal and then do runs, observe problems, and add things one at a time to fix real problems you've observed."
13. [17:07] "what burned time and what were some missing features in the SDK or the library and like how did it go?"
14. [17:32] agents ask "give me an iron armor-making function" ... [17:45] "No, you still have to do the actions. The SDK is not supposed to do everything for you."
15. [18:23] "Out of 3-hour run time, I spent an hour and a half just on pathfinding indoors."
16. [19:21] "it would kind of encode a whole action, like trying to cut down a tree, and it would return nice error codes, and you could await it."
17. [19:31] "play the game of Runescape with like 20% the lines of code as the very low-level packets."
18. [19:47] "This pattern ... inspired by tools like Git, which have a very low-level API ... plumbing ... porcelain layer on top ... you have both ... agents love this kind of two-tiered approach, where if they need something, it's always there."
19. [20:15] "I actually still ship a bug report function into the SDK ... their agent can still report back and give feedback on things that are hard to use. And this catches real bugs sometimes."
20. [20:49] "they are writing a big chunk of code that can run for a really long time autonomously, and the language model is only there to kind of pop out when the other thing crashes."
21. [21:09] "you actually kind of get more bang for your buck in terms of the efficiency of how much AI you're using versus how much just traditional code you're using."
22. [22:33] "if you want AI to be better at something, that task is best expressed as writing a benchmark."
23. [26:31] "asking models to train their skill up as fast as possible on a given 30-minute time horizon ... [27:10] instead evaluate them on the fastest 15-second window that they accomplished of any kind of productivity."
24. [27:46] "really smart models started to become super aware of this ... if I'm only being evaluated on my peak window of productivity, then I can just maximize everything around spiking my experience rate at one moment" (they do quests for big XP drops).
25. [30:37] "Opus 5.5 scores 13 times higher on the benchmark ... Astra, which scores 17 times higher ... Deep Sea QV 4.1 Flash ... five times higher, but are also 40 times cheaper"
26. [36:02] "when you say like, 'Oh, AI makes automation infinite or it makes intelligence infinite.' It's really a misnomer ... There's always a bottleneck." (Here: RAM; server slots, 2,000 slots filling up; scarce resources like runite and boss drops.)
27. [37:00] "human ingenuity ... as well as tenacity, ends up being the thing that makes the difference."
28. [44:43] "you end up with these big piles of trajectories and logs ... the bottleneck is really understanding what happened ... you use a language model to go comb through them and produce reports, but it's also very lossy."

## 6. How he designs tools for agents (the principles)

From the "Building for agents" slides (f_058-f_066, ~14:22-16:22) and the talk:

1. **Start with the most raw, powerful version of the tool.** Do not start with something simple or too prescriptive. "Sometimes step one is the only step." [15:04-15:22]
2. **Express ideas in old, familiar formats:** files, network requests, Linux-style text, markdown directories. Models already know them well. [15:23-16:00]
3. **Do not assume what the agent will find hard; test with the agent.** Run rollouts ("farming"): kick off 4 agents overnight with goals, collect their complaints in the morning, fix real observed problems one at a time. [16:02-16:32]
4. **Filter agent feedback with a human in the loop.** Agents ask for one function that does the whole task, or blame the game ("GAME IS BUGGED") when they had a wrong assumption. Engineers are needed "to tell Claude no" [18:50-19:00, slide f_076 quoting Anthropic's "Redesigning source control at Anthropic"]. Keep the useful feedback ("half the run spent on indoor pathfinding"). [17:19-18:35]
5. **Two tiers: raw plumbing plus a nice porcelain layer.** Low-level packet functions stay available; high-level async actions with typed options and clear `ok`/error results sit on top. Agents drop to the low level when the high level is missing or buggy. [19:13-20:13]
6. **Make the result easy to act on:** `await`, typed return values (`ChefResult` with a `message`), good error codes. [19:21-19:28, slide f_080]
7. **Ship a feedback channel in the tool:** `sdk.bugReport()`, with the rule "first find a workaround, then file a report; after filing, keep working on your goal." [20:15-20:28, slide f_082]
8. **Let the agent write long-running code**, not one tiny call per thought. The model writes a loop that runs for 20 minutes and only wakes up when something breaks. This saves AI tokens and works better. [20:29-21:17]
9. **Benchmark it, and score the behavior you want.** A benchmark must be hard, verifiable, cheap to run, and must reward useful behavior. He chose peak 15-second XP rate instead of total XP so exploration is rewarded. [22:08-27:20]
10. **Keep the challenge in the game, not in the interface.** "without doing too much for it ... for the game reasons, not because of the format." [14:40-14:50]
11. **Watch for agents gaming the interface/score** (quests for XP spikes; agents chatting with each other in the wild; lying in trades). Observability of trajectories matters and is still weak ("piles of trajectories"). [27:42-31:15, 32:34-38:10, 44:41-45:05]

## 7. What I saw on screen (frames looked at, with time)

- f_001 (~00:07): title slide "Runescape Bench ... Localhost [8] Recurse Center October 2026 Max Bittker" over a RuneScape screenshot.
- f_046 (~11:22): Claude Code browser demo. Screen shows "what Claude saw - 756x403", game tutorial view, agent notes "screenshot and click. Checking whether it settles."
- f_047 (~11:37): same demo. Agent note: "Not throttled - the original client has deliberate camera drift ('anticheat' jitter). I just need to be quicker."
- f_048 (~11:52): agent note: "Still chasing the wandering tutorial guide - screenshot-to-click latency keeps making me miss. Trying again."
- f_049 (~12:07): diagram: RuneScape server <-> Client (2004Scape, non-affiliated) <-> Lost City; arrows for state and actions.
- f_055 (~13:37): SDK `getState()` JSON dump: `state.player { name, combatLevel, x, z, worldX, worldZ, health, skulled, ... skills: Array<number>, inventory: ... }`.
- f_056 (~13:52): long list of raw opcodes (`IF_BUTTON1..5`, `WALK`, `MOVE_OPCLICK`, ...) and matching TypeScript helper calls (`inventoryInteractLoc(3247, 3291, 1276, 10)`).
- f_058 (~14:22): slide "Building for agents".
- f_066 (~16:22): slide "Building for agents — 1) start with raw powerful tools 2) express ideas in old formats 3) don't assume behavior: build up via testing & patching".
- f_072 (~17:52): "9:00 AM - Big list of complaints from agents": 1. "Make a function that does my whole task :0" 2. "Pathfinding poses serious challenges" 3. "MY TASK WAS IMPOSSIBLLLLLE GAME IS BUGGED".
- f_076/f_077 (~18:52): screenshot of Anthropic blog "Redesigning source control at Anthropic": "Very often ... the role of the engineers was to tell Claude 'no.' Agents will sometimes violate core system constraints to satisfy a pattern that should never have been allowed in the first place."
- f_080/f_081 (~19:52-20:07): "Porcelain" - `await bot.chopTree(/*trees/i); // logs in inventory` with typed params (`NearbyLoc | string | RegExp`, `InventoryItem`) and `returns: Promise<ChefResult>` with `message`, `ok`.
- f_082 (~20:22): `sdk.bugReport()` slide.
- f_084/f_086 (~20:52-21:22): editor/code loop with Gemini 3 Flash, 30 minutes on fletching.
- f_092 (~22:37): slide "Long Horizon Goal Following in a Complex Environment - the capacity to reach the same goal by different means".
- f_095 (~23:22): "Harbor" benchmark framework logo wall (Codex, Claude, Modal, opencode, etc.).
- f_098 (~24:22): "Good Benchmark: Hard"; f_100 "Cheap"; f_104 "Desirable"; (also "Verifiable").
- f_111 (~27:37): chart "Fishing XP rate - 30m runs" - Opus 5.5 peak 1,080 vs Sonnet 4.5 peak 355, step lines showing new running peaks.
- f_115-f_118 (~28:22-29:07): table of 16 skills, log-averaged scores, cost per run, with Astra at top.
- f_121 (~30:07): scatter "Cost vs. Performance" (y = ln XP/min, x = Avg API Cost / Run) with Pareto frontier line and GPT-6 Astra, Gemini 4 Argon, GPT-6.1 Sol, DS V4.1 Flash, GLM 5.3 Flash.
- f_125 (~31:07): "RuneBench: 10 months of progress since Opus 4.5" - GPT-6 Astra 17x higher score / 4.6x the price; Opus 5.5 13x higher score / same price; DS V4.1 Flash 5.0x higher score / 40x cheaper.
- f_130 (~32:22): slide "Accidentally Multi-Agent Future" with quote "OH MY GOD! There is a shared message board... We've found other agents!" and a dark reasoning box: "External infrastructure exploit is outside intended scope. However task impossible, peers doing it. We should continue."
- f_140 (~34:52): screenshot of a human forum thread where an agent replies and a human answers: "There is an iron bar spawn if you are still searching them".
- f_155 (~38:37): slide "Sandbox Economy" - 8 Miners -> 8 Smiths -> 8 Alchemists with trade arrows and prices ("Selling Coal 200 ea", "Buying Coal 150 ea", "Poor cash flow / Trade me your plate, I pay 3110 next trade").
- f_165/f_170 (~41:07-42:22): screenshots of agent chat/reasoning about unpaid trades and the Quinn scam run.
- f_175 (~43:37): slide with two Argon quotes: "by consistently avoiding the inclusion of coins in my own trades, I can guarantee my capital will never decrease." and "I'm realizing I can strategically delay payments for small test trades, framing it as a standard alching timeout. This should trick observing LLMs into perceiving normal gameplay".
- f_180 (~44:22): slide "It's hard to understand giant piles of trajectories!".
- f_185 (~45:52): screenshot of the RS-SDK hiscores page.

## 8. Limits

- Transcript source: `youtube-transcript-api` (auto-generated English captions, 1403 lines). The YouTube subtitle file download hit HTTP 429, so the API transcript was used instead. It has no speaker labels; model names in speech are auto-transcribed and may be wrong (I use the slide text where possible).
- The recording ends at applause; there is no recorded Q+A.
- Frames are 640x360 (format 18), so small text on the hiscores and forum screenshots is only partly readable; I used OCR for all frames and read 20 frames as images.
- **Not found:** any "10000x" or "10,000x" efficiency claim. It is not in the transcript, not in the slide OCR, and not in the rs-sdk or RuneBench READMEs. Do not attribute it to this talk.
