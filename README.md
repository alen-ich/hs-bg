# HS BG Overlay

Local, experimental Windows companion for Solo Hearthstone Battlegrounds. It reads the game's ordinary `Power.log` and displays a separate native overlay with an optional companion window. It does not inject code, read game memory, or perform game actions.

## Language

Open **Настройки → Язык** or **Settings → Language** to switch between Russian and English. The choice applies to the desktop window, overlay, card previews and match reviews. Versions with only an English card-name checkbox start in Russian on upgrade. The language is shared across layout profiles. Custom notes and template names stay as written. Missing catalogue entries keep their source names.

## Start

1. Close any previous overlay with `Ctrl+Shift+Q` (otherwise the global shortcuts conflict).
2. Download the [Windows ZIP](https://github.com/alen-ich/hs-bg/releases/latest/download/HS-BG-Overlay-Windows-x64.zip), extract all four files and run `Setup.exe` once. Users of 0.4.0 need this one-time install to enable automatic updates. Open **HS BG Overlay** from the desktop shortcut. The desktop companion opens independently of Hearthstone. The overlay becomes visible when Hearthstone is foregrounded.
3. Start a Solo Battlegrounds match. The application discovers the log directory from the running game executable.
4. Automatic local Windows OCR reads the five tribes below **Choose a Hero** on the top-center banner using magnified crops. If that fails, hover over Bob's deck on the right during the match until the tooltip is recognized (keep it visible for a few seconds). The **Match** tab shows whether a race was recognized by OCR or set manually. English and Russian Windows OCR language packs are supported; manual corrections remain available.

| Shortcut | Action |
|---|---|
| Ctrl+Shift+O | Toggle overlay |
| Ctrl+Shift+E | Toggle overlay editing; drag to reposition |
| Ctrl+Shift+R | Reset anchor, opacity, panel and text scale, and label positions |
| Ctrl+Shift+M | Open or bring desktop companion to the foreground; hide it when focused |
| Ctrl+Shift+Q | Quit application |
| 1 | Match HUD (hero stats / recruit / combat) |
| 2 | Visual build guides; press again to cycle pages |
| 3 | Plan, projected actions and budget |
| 4 | Sale review by board slot |

Number keys work without modifiers while Hearthstone is foregrounded and the transparent overlay is enabled. They are observed without consuming game input; typing in the game can also change the HUD tab. During overlay edit mode the tabs can be clicked instead. Meta tiers list up to six builds per page, with key cards and confirmed lobby exclusions applied; the companion retains the full strategy details.

Preferences are stored in `%LOCALAPPDATA%\hs-bg-overlay\settings.json`; hero statistics and card aliases are cached locally. Opponent previews and manual lobby-race confirmations reset on each new game. After a Solo reconnect within the same log, a confirmed hero choice and prior observations can be recovered when the build, game seed, local player, hero entity, hero card and turn progression agree. Pending legal actions are always read anew. Personal history stays in `%LOCALAPPDATA%\hs-bg-overlay\history-v1.json`. Closing the companion window leaves the overlay running.

The Match page shows the first action. Plan compares spending options in the tavern. History → Тренер opens a local turn review using recorded actions, with no account, subscription or AI service.

## Desktop companion

The companion opens on **Мета сборок**. Its sidebar collapses automatically below 820 logical pixels. Use the bottom arrow on wider windows to collapse or expand it manually. The grid/list choice and sidebar preference are saved locally.

- Search by composition, minion type or card name in either language. Tier filters apply after the lobby exclusions. Click a row or tile for the core, available support cards and transition criteria.
- The star toggles shop highlighting for one build. It works independently of expanding the row. The in-game HUD retains its compact pages and 1, 2, 3 and 4 controls.
- **Матч** displays the tavern and the board in slot order. Hover over a portrait to inspect its name and available stats. Expand **История встреч** for recorded boards.
- The companion requests visible card art by card ID from the HearthstoneJSON 256px JPEG endpoint. It sends no player details, OCR images or log files. Cached portraits are stored in `%LOCALAPPDATA%\hs-bg-overlay\cache\portraits`. Failed or unidentified art uses initials and the original name in the tooltip. Three background workers share a bounded queue and the GPU cache retains up to 128 portraits at 224 × 224 pixels.

## Contextual HUD

**Контекстный HUD** is on by default in Settings. The Match page focuses on the current decision, from hero selection through recruitment, Discover, Timewarp, combat and the final result. The number keys still work while the game is focused. Press **1** to return to the automatic view, **2** for builds, **3** for details or the turn plan and **4** for sales in the tavern. In practice mode, **3** reveals advice for the current decision.

A manual page stays open during rerolls and purchases. The HUD returns to Match on a new phase, a new Discover choice or a new recruitment turn. Waiting for log updates does not reset it. Turn off **Контекстный HUD** to keep the original tabbed layout and switch manually. With automatic hints, hero ratings appear above the portraits and Discover advice below the cards. A complete set of ratings or a recommended pick replaces the duplicate panel. Combat shows the odds bar when available. Press **3** for details. Hovering a shop card hides the row labels even when hover details are off.

During play the panel uses a free side margin of the centered playfield. It narrows or switches sides if necessary. If neither side fits, a short top hint replaces the panel. Use **Ctrl+Shift+M** for the full companion. Editing mode still allows free positioning. Widgets prefer free space outside the leaderboard, timer, tavern, board, hand and gold. They can shrink or disappear when space is tight. Geometry is estimated from client size and log slots, so alternate game layouts and custom calibration can still cause overlap.

## Local coach and custom builds

- **1 Матч** shows the next step. Open **3 План** for the budget, follow-up steps, trade-offs and positioning. **4 Продажа** shows the value and cost of selling each minion. After the first observed attack the top of the game window shows win, draw and loss percentages when an estimate is available. The strip keeps the turn number and original estimate during the following tavern. Each side shows average hero damage over all simulated outcomes and the chance of taking lethal damage, accounting for armor and the known damage cap. A dash marks unknown data. An ≈ indicates incomplete effect coverage. The opponent board takes priority on hover. If there is too little space, the odds appear inside the HUD.
- Browse the card pool in the game. The custom build editor supports searching for a purpose such as `снять щиты`. The Russian card catalogue comes from the same numbered HearthstoneJSON build. English remains the rules source.
- In **Мои сборки**, save selected cards, assign roles and select up to seven cards for the final board. Apply template markers explicitly. Import a BG1 code to preview and save a copy. Export includes the title and transition condition, with a separate checkbox for notes. Treat these fields as public when sharing the code.
- Turn on **Самопроверка** in Settings to hide tavern hints until you press 3. A changed shop hides them again. Hero selection is separate.
- **История → Тренер** uses local history. The coach stores up to three confirmed decisions per turn, with the pre-action board, costs and feasible single actions. It can compare buying, refreshing, upgrading and untargeted powers when supported by the log. It does not reconstruct a full multi-step recommendation, ranked feed or battle outcome for an old decision. The suggested topic needs two distinct games among the last ten with turn reviews. Comparison uses two separate ten-game groups and reports missing evidence. Only current, checkable rule records contribute to these ratios.
- The coach and sharing format need no external AI, key, account or subscription. Existing optional statistics, portraits and catalogues still use their data providers. Local rules and saved history work offline.

## What is available

- Hero selection: names, tier and placement statistics (depending on Manacost data availability).
- Recruit state: turn, tavern level, gold, board and shop; the last valid board is frozen during combat.
- Opponent history: last observed board per player, based on the first logged attack. Start-of-combat effects may already have changed that board. No attack or missing opponent metadata means no confirmed snapshot.
- Lobby tribes: foreground-only OCR recognizes the five tribes on the hero-selection banner or the explicit available-race tooltip. It magnifies two focused image regions, validates five distinct supported tribes, checks the excluded list when visible, and requires agreement between the two differently processed crops or two consecutive captures in the same match. Recognition and manual corrections live in the companion Match tab. Manual selections take precedence. Shop observations never exclude a build. Key 4 is unused. OCR can be disabled in settings.
- Build direction: the HUD looks for Tier 5–7 core or commitment minions from the current composition feed. A pinned or clearly established build constrains suggestions. Board cards take precedence over playable hand cards and prospective offers. The HUD shows matching offer slots or a missing target. 32 local rules cover high-tier minions and their synergies even without the composition feed. The matching local catalogue filters missing targets against the lobby. Local rules do not create or pin a meta build.
- Hand economy: Tavern Coin and Wealthy Bounty count only when the game reports a playable hand option. A projected purchase requires a known minion price rejected solely for lack of gold and a relevant target. The HUD shows how many spells to use before buying. The displayed gold balance always comes from the log.
- Meta builds: Manacost's documented `hsreplay_battlegrounds_comps` strategy dataset; single-tribe families are filtered according to the OCR-confirmed or manually confirmed lobby. The actual live dataset was verified in the native companion on 28 December 2026 (22 strategies for patch 37.2.2). Data must have been fetched after the current patch started, but upstream patch attribution is not independently verifiable. Optional synergy and commitment cards are only shown when supplied. No build is invented when the source fails.
- Tavern action advice: a primary action (buy a minion, buy a known spell, level, or refresh) using prices and action availability from the local log. Leveling uses a conservative turn/board/health rule, not a combat prediction; if a minion is already out of reach, a paid refresh can instead leave at least one gold to search for a cheap spell. The advisor protects core cards and triples and flags a pair lost by a low-gold refresh. Echoing Roar highlights a friendly target, preferring the current build and Divine Shield. Known spells are evaluated by card ID, target availability, cost and board fit. Hasty Excavation can bridge a one-gold gap. The log must confirm a safe health purchase or a playable spell in hand and link the target minion to a purchase rejected solely for insufficient gold. The overlay updates the next step after each action. Other health costs remain separate from gold. Minion purchases retain the validated Manacost impact signal when available. No guarantee of optimal play.
- Timewarp Shop: automatically recognizes the local `BG34_BlackMarket` choice list and the alternate-tavern phase. Match and Action HUD pages show remaining Chronum, logged card costs, S–F tiers / average placement from Manacost's separate current-patch Timewarp slice (All MMR), and a heuristic affordable bundle. The list refreshes after each selection, including when the engine still reports combat. Board tribe, triples, original hero context and limited verified second-power synergies affect ranking; unknown effects are not inferred. No gold upgrade or refresh recommendation is shown in this phase.
- Hero-aware strategy ranking: the confirmed local hero is resolved from hero selection and the live player/hero entity, including catalogue skin aliases. Manacost's per-hero details provide current-patch tribe-level average placement and sample size, tavern timing, and power usage by turn/tier (Top 50% MMR). Both HUD and companion preserve the global tier while ranking by a bounded blend of tier, hero tribe statistics (minimum 100 games, shrunk toward a neutral score), hero key cards and known power synergies. Tribe-level numbers are not exact sub-build statistics. Confirmed absent tribes remain excluded.
- Hero-aware actions: the hero's tavern curve may support or delay leveling while preserving affordability and health checks. A confirmed available original hero power may be recommended based on usage statistics or a verified early Cenarius rule. Changed powers disable original-power rules. Minion and known spell purchases include limited hero-specific bonuses; refresh budgeting uses confirmed minion prices. General advice is retained when data is unavailable. Bespoke power-effect rules are not exhaustive.

Statistics have no age-based expiration: a snapshot may be days or weeks old, provided its timestamp is within the last verified live patch. A successfully detected patch change invalidates previous-patch meta snapshots. Temporary refresh failures retain the last verified meta data in memory; if a patch cannot be verified for hero statistics, the UI explicitly labels this. Provider `stale` flags and age alone do not invalidate statistics. The app still rejects malformed responses, inconsistent snapshot metadata and timestamps outside the known patch.

## Development

Install Rust stable and a compatible Windows toolchain. Run from the repository root:

```powershell
cargo fmt --all --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
```

For the local GNU toolchain prepared under `target/poc-tools`, see `POC_RESULTS.md`. The executable is normally located at `target/release/hs-bg-overlay.exe`. Stop any running copy before replacing it. Publish the desktop package with `.\tools\publish.ps1` from PowerShell.

## Limitations and use

This is an unsigned experimental build, not an official Blizzard product. No approval from Blizzard or the data providers is claimed. Blizzard's [Anti-cheating Agreement](https://www.blizzard.com/en-us/legal/simple/cd5930c0-2784-420c-a23d-1e0d6ff8599b/anti-cheating-agreement) and applicable tournament rules still apply. Confirm permission before relying on real-time recommendations in competition or redistributing external data publicly. Direct third-party APIs are not scraped around access restrictions; unavailable data is not displayed as verified current data.

The app sends requests for public statistics and card catalogues, including the public card database ID of the selected hero for its detail endpoint; raw log contents, player names and match IDs stay local. OCR captures the visible foreground Hearthstone client, processes focused top-center or right-side crops in memory through Windows OCR, and does not save or transmit screenshots or recognized text. The build is tested against Solo logs, not Duos, all reconnect scenarios, multi-monitor mixed DPI, or exclusive fullscreen. If the game truncates its log, the HUD stops presenting live state until the log can be read again.

Data documentation: [Manacost API](https://github.com/Manacost-Labs/api.kolodahearthstone.com/blob/main/docs/API.md), [minion stats](https://github.com/Manacost-Labs/api.kolodahearthstone.com/blob/main/docs/BG_MINION_STATS.md), [log research](https://github.com/PeytonNowlin/Tavern-Lens/blob/main/docs/research/minion-pool-and-tribe-inference.md).

## In-game HUD and spatial labels

The four values at the top of the Match tab show turn, tavern tier, gold and effective health (including armor). The highlighted action includes its price, remaining budget and a portrait for a minion or spell. Hover details appear below the advice. Tiers are color-coded by badge, and a gold star marks a pinned build. HUD and companion use installed Windows fonts with built-in fallbacks.

The panel starts on the right with Russian controls and English card names where available. Settings control its anchor, opacity, text size, scale and hover details. Custom positions from earlier versions keep their left anchor. Ctrl+Shift+R restores the right anchor. Native marker fonts scale with their rectangles.

- **1 Матч** follows hero selection, waiting, recruitment, card selection, Timewarp, combat and results. The result stays for 15 seconds on this page. The companion keeps the last known board. With automatic hints off, switching phases preserves the selected tab.
- Hero plates use the slot positions from the log. The highlight reflects the lowest global average placement. Lobby tribe matches are displayed separately. A partial, unsupported or obscured set falls back to the side list.
- **2 Сборки** paginates according to available height. In the companion, star a build to mark its core cards by ID. English names are a fallback when IDs are missing. Individual cards can also be pinned on the companion Match page during recruitment. Pins used in a match reset for the next match. A build starred between matches carries into the next game.
- **3 План** adds the action list, costs and more details. The alternative uses the same starting budget. Hovering over a slot reveals its details in the side panel while Hearthstone keeps mouse input.

Shop markers emphasize the main buy, triples, pairs, core cards, pins and synergies. Ordinary cards stay clear. The level and roll recommendations also get toolbar labels. Timewarp uses Chronum and a separate purchase plan.

The default tavern geometry is measured against a 1920x1080 game view and scales by client height; it assumes a centered, equally spaced contiguous row. Ambiguous or incomplete slots, combat and open choices suppress tavern markers. The HUD stays click-through unless editing is explicitly enabled. Ctrl+Shift+E permits position and spacing calibration, and the Settings tab allows independent shop and Timewarp layouts. Timewarp labels are opt-in until calibrated on a real Timewarp view; the working ranked Timewarp list remains available regardless.

### Build plan and opponent history

- Star a build in **Мета сборок** or open it and press **Закрепить сборку**. The pinned title and **Открепить** stay above the list even when search filters hide the build or data is unavailable. The Plan tab and Match window list matching core offers in shop order. The green bar shows the share of core slots on the board, including accepted substitutes. Cards in hand or in the shop do not advance it. During recruitment the pinned strip counts distinct core slots filled on your board. Timewarped Sanctifier can fill the Surging Sanctifier slot as a marked substitute. This does not merge their triple identities or change build scores. Owned core minions in hand appear separately, even on a full board. The denominator is the size of the published core. Each portrait has a name and status. Gold means missing, blue shows the shop slot green means on the board and purple means in hand. A shop card counts once played. Hover a portrait or its caption to see the base card, tier, effect, tribe and stats or spell price, plus status. Cards in the build browser use the same preview. If the matching HearthstoneJSON catalogue is unavailable, the preview falls back to art and name. A packaged bg-names-<build>.json next to the executable can supply the matching catalogue offline. The preview stays click-through and hides when you move away or edit the layout. The strip shows up to seven cards, prioritizing shop offers and missing cards for larger cores. The Match page shows the full list with hover previews.
- With no pin, the planner detects Menagerie (Солянка) on boards of at least five minions with four different known types and one payoff, or three types and two distinct payoffs. It recognizes Mantid Queen, Eclectic Musician, The Last One Standing and Gatekeeper Amalgam. Repeated types and All do not add extra types. A pair of Dragons or a single Mech target does not trigger tribe or Magnetic recommendations in this plan. Compatible targeted buffs highlight Gatekeeper Amalgam by board slot.
- Purchase advice follows the starred build when eligible. Without a pin it looks for two distinct core cards on the board, or a core card and a separate commitment card. In a tie or without matching builds, a unique leading tribe with at least three minions can guide purchases. A shop offer alone cannot change the plan. A hero bonus can break a tie between aligned minions. Off-plan cards need independent value, such as a pair, triple or Venomous. Magnetic alone does not justify a purchase outside an established Mech plan. Timewarp still considers its own statistics and Chronum budget.
- **3 План** and the companion Match page show the next target, a possible transition and a positioning hint when available. A transition needs two distinct core cards or one plus an affordable offer or a separate commitment card. Lobby filters and hero ranking apply. The suggestion only replaces your pin if you select it. Positioning uses visible slots, Taunt and Divine Shield. It does not simulate combat.
- In the companion, open **Матч → История встреч** and expand **Прошлые встречи** to compare earlier boards for the same opponent. Each snapshot is taken at the first confirmed attack. The combat widget shows that snapshot for the current encounter. A fight without a confirmed attack may be absent.
- Hover over a portrait in the left-hand Solo leaderboard during a match to see the last recorded turn, minions and stats. Each minion has its own attack, health and observed keywords. The **Триплет** ribbon identifies a golden card ID, regardless of how it became golden. The naturally golden Aureate Laureate is marked **Золотая**. The player's total triples can include minions no longer on that board. The overlay matches the current row to the player ID in Power.log. Your own row and unresolved positions show nothing. An unseen opponent has no snapshot yet. This click-through preview uses the standard eight portrait positions and follows **Соперники в бою и при наведении** and the **Соперник** widget setting.
- In **Настройки → Виджеты в игре**, or **Ctrl+Shift+E → Виджеты**, select a widget and drag on the map. Visibility and position are saved independently for each widget. Ctrl+Shift+R resets positions. Windows remain click-through. They move aside or hide if space is occupied by the panel or shop labels. Clients smaller than 680 × 420 physical pixels use only the standard HUD and labels.

### P4 personal history

Open **История** in the desktop window. Connecting to the game's log folder also imports older Solo sessions in the background. A confirmed hero selection, a tavern snapshot and the final game-complete event are required. The session and the recorded start time identify a match. Incomplete logs and mid-game spectator sessions can be skipped. All local accounts using the same Windows profile and game log folder share this history.

- **Партии** shows the last known recruit board, placement, tier and turn. Expand a turn to inspect the recorded purchases, sales, refreshes, tavern upgrades and hero power activations. The last tavern options before combat supply the remaining gold and available actions. Missing options can leave gaps.
- Recurring signals count distinct games with two or more gold left, an affordable paid power or an unfrozen affordable third copy. These are review prompts. Saving resources and skipping an action can be intentional.
- **Герои** and **Сборки** show games, mean placement, top-four rate and wins. Unknown placements are excluded from placement calculations. A unique best match with at least two different core cards identifies a build. Otherwise the board's dominant tribe or mixed strategy is shown where possible.

### P5 Windows distribution and automatic updates

The Windows ZIP release workflow builds and tests pull requests to `main` and uploads a seven-day test artifact. Only a push to `main` publishes a stable GitHub Release. The workflow adds the Actions run number to the patch component of the base version in Cargo.toml. Pull requests can leave gaps. Reruns keep the original version. Increase the minor or major component to start a new series. Only the runner's disposable checkout gets the generated version in Cargo.toml and Cargo.lock.

CI extracts only the checksum-pinned card catalogue from the public 0.4.1 ZIP and builds both executables from source. To refresh the catalogue, update the source, filename and checksum in `tools/windows_release.py`. Publication checks the uploaded asset digest before making the draft public. A slower older build can publish its own release without taking Latest from a newer build.

The Windows job also renders a sample match in Russian and English using the client's own HUD. It loads five public portraits and does not capture the desktop or player data. The PR artifact includes both JPEGs and their panel coordinates. On main the workflow attaches the JPEGs beside the ZIP and writes the coordinates into an `hsbg-preview-v1` HTML comment in the release notes. Keep the comment when editing release notes. The landing page uses its bundled screenshots if the metadata or images are unavailable.

Preview export errors fail the PR check. On main an export error reports a warning and permits a ZIP-only release. A mismatch during upload verification keeps the release private.

Run `.\tools\publish.ps1` after source changes. The script uses the local Rust toolchain, offline dependencies and .NET Framework 4 C# compiler. It builds in `target/package` and publishes one stable folder, `target/dist/current`. To supply another catalogue use `-Catalogue <path-to-bg-names-BUILD.json>`. Run `Setup.exe` in this folder once on a trusted fixed local drive. It installs for the current user under `%LOCALAPPDATA%\Programs\HS BG Overlay` and creates a desktop shortcut. Directly opening `hs-bg-overlay.exe` skips the launcher.

Starting with launcher 0.4.1, the desktop shortcut checks the public GitHub Releases API before starting the overlay. It automatically downloads a newer stable Windows ZIP from `alen-ich/hs-bg`, verifies the asset size and GitHub SHA-256 digest, checks the manifest version against the tag and verifies both payload hashes. Only the app and card catalogue are installed. Network and validation failures leave the installed app available. See `update-error.txt` in the installation folder for the last error. The updater trusts this repository and GitHub over HTTPS. The files are unsigned.

Publish a stable release marked Latest with a higher tag such as `v0.4.2` matching `release.txt`. Attach `HS-BG-Overlay-Windows-x64.zip` containing `Setup.exe`, `release.txt`, `hs-bg-overlay.exe` and the named catalogue at the archive root. A new launcher itself requires running Setup again. Setup forgets the extraction folder by default. For development only, `Setup.exe --local` also checks the original trusted folder before GitHub. Anyone who can modify that folder can replace the client.

The game build selects the exact card catalogue. The separate catalogue worker looks in the cache and package, then fetches the matching HearthstoneJSON build and retries missing builds after a minute. The planner responds immediately to log and pin changes, with up to one second for background hero data.

### P6 turn planning

In the regular tavern, **1 Матч** shows only the opening action. **3 План** shows the budget, the known sequence and an alternative when available. The plan is recalculated from live game options. Shop markers use the same opening as the panel.

The search compares eligible purchases, refreshes, tavern upgrades and hero powers from the same budget at each step. The detailed panel ranks the best opening per action type by the projected sequence and shows its first cost and immediate remaining gold. A sale can fund a power only through a confirmed safe sale. A legal power with an unknown benefit can be shown without a rank. The planner uses known power rules and matching turn and tier usage data for the original hero power. Usage is a heuristic. Scores do not predict win probability.

Triples, core purchases and mandatory hand actions retain priority. Purchases reserve board space and hand capacity until a supported play releases that capacity. Refresh value depends on the remaining purchasing budget, board development, build commitment and opponent threat. A refresh, random effect, hero power or triple ends the projection. Search memoizes equivalent states and falls back to the usual action sequence if it hits the 128-state budget.

### P6.3 sale review

Press **4** during recruitment to see the board in slot order. Press **3** to return to the turn plan. The desktop Match view includes the review below the plan. Each row shows the estimated gold return and the minion’s share of the current visible board strength before replacement. Missing stats leave the percentage unknown. Only sales in the current first action are highlighted in green.

The planner checks legal sale targets and protects pairs, golden cards, pins, build pieces, counters, combat effects and persistent engines. It weighs immediate power lost, supported end-of-turn buffs, one-time Battlecries, sale proceeds and known token returns. On a full board an otherwise eligible body over the early stat cap can be considered at up to 5% of total visible strength (3% under threat). This exception requires complete stats and excludes Sellemental. A tribe match alone permits a direct full-board upgrade to the same tribe. The replacement must improve the board after accounting for lost scaling. A triple can justify selling to fund the purchase. A returned Droplet counts toward a hero power plan only when it fits. It cannot occupy a slot that is reserved for a replacement. Live sale values override defaults. Ordinary sales default to one gold and Freedealing Gambler defaults to three. Conditional bonuses require log evidence.

### P6.4 Multi-step economy

The turn plan can sell a low-impact minion, buy and play Shell Collector, spend its Tavern Coin and then buy another minion. It can combine known resources to fund a purchase, a tavern upgrade or a rated hero power. The detailed view shows the income and balance. A rejected action becomes a projected option only when the log identifies a gold shortfall and the simulated budget covers the price. Live options are checked again after each action.

Supported sources include Tavern Coin, Wealthy Bounty, Hasty Excavation, normal and golden Shell Collector, Minted Corsair and confirmed sale proceeds. The planner counts hand and board slots, protects sale targets and checks health costs. It avoids spending income solely for a refresh. It does not assume a further sale of a newly generated token, a future-turn payout, extra Battlecry triggers or the result of a random effect.

### P6 completion

The detailed turn tab totals income, gold spent, remaining gold and known health costs. Projected power funding is checked again after purchases, including available targets, reserved summon space and safe sales. Golden Shell Collector and Minted Corsair can leave an unneeded coin in hand. That card uses capacity and becomes spendable on the next confirmed hand update. The panel explains where uncertain effects or the search limit stop lookahead.

### P7 Solo combat simulator

1. **Creature effects.** The simulation resolves attacks, defensive keywords, cleave, Rally, Avenge, buffs on loss and summon, scaling stats, and selected start-of-combat effects. Printed stats and observed enchantments are separate. The approximation warning covers complex boards, incomplete information, and effects with variable magnitudes.
2. **Deathrattles and summons.** The audit checks the printed Deathrattles of the current normal and golden pool against the effect registry. The HUD splits starting bodies by combat effects, resources for later turns, and unrecognized triggers. It does not count every nested effect. Repeats, overflow, delayed summons, Reborn, resummoned Mechs, attached effects, and known hand minions share the combat state. Random minions use the catalogue with known lobby bans. Their distribution and historical bonuses are estimates.
3. **Powers and spells.** Practice uses active or confirmed effects, including Wingmen, Swatting Insects, Embrace Your Rage, Rapid Reanimation and Reborn Rites. Tavern spells include buffs, an immediate attack, an enemy Health change, delayed Beetles, repeated Deathrattles, and Unholy Ritual. During a live battle the first attack snapshot already contains opening changes. Do not run the start phase again. Earlier opponent snapshots retain visible combat attachments. Unknown enemy hand cards and undisclosed effects are not inferred.
4. **Comparison.** Practice compares the starting order to a finalist using 2,048 fresh trials per side. The HUD shows a move only above five percentage points of win gain and four points of win plus half-draw score, with an estimated lethal-risk increase under two percentage points when measurable. Locations refer to the original numbered cards and destinations are applied in sequence.
5. **Positioning.** One background job screens up to 5,039 alternative orders, protects key scaling units from moving ahead of their enablers, and resamples the leading candidates. A new board invalidates pending results. This is a sampled recommendation against a recent historical row. It cannot guarantee the optimal order against a hidden current opponent. No game inputs are sent.
6. **Validation.** Set HS_BG_TEST_NAMES to the matching catalogue and HS_BG_TEST_POWER_LOG to a Solo Power.log. Run `cargo test --release --offline --locked replay_estimates_battle_openings -- --ignored --nocapture`. Predictions are frozen at the first attack. A later hero attack identifies the winning side. For build 258741 a draw requires both rows empty at the end of minion combat (tag 3534 goes to zero), followed by a confirmed return to the tavern. Missing events alone never count as draws. The multiclass Brier score is the mean sum of squared errors across the three unrounded probabilities. Lower is better.

#### Combat replay checkpoint (0.2.6)

Five local Solo logs contained 176 live openings. Six were missing required information, leaving 170 estimates. On 156 decisive battles the winning side was strictly most likely 137 times. On 14 confirmed draws the draw was strictly most likely 7 times. Overall that is 144/170 (84.7%) and a mean three-class Brier score of 0.188. Two actual winners received a rounded 0%. These are retrospective checks on a small, reused sample. They do not establish calibration on future games or accuracy against hidden boards during recruitment.

The local build 258741 catalogue has 251 pool entries. The normal and golden rules each classify 24 printed combat Deathrattles and 22 resource or tavern effects. Initial boards across these replays had 324 Deathrattle-tagged bodies, with 181 modeled combat effects, 143 resource or tavern effects and zero unclassified bodies. Classification is a check of rule selection, not proof that every interaction resolves as on the game server. Random generation, incomplete hands, special powers, copied effects, simultaneous trigger order, and accumulated bonuses may differ.

### P8 Strategy and shop comparisons

Tab 3 shows the direction of the board independently of the pinned build. Two distinct core pieces and a unique lead are needed to name an actual composition. The planner uses known two-turn stat growth, supported high-tier pieces, lobby competition, and risk to adjust the relative value of buying, levelling, or rolling. Only already legal options are scored. Recent opponent snapshots show competition for core cards or for a tribe. They cannot tell how many copies are still in the pool.

The desktop Match page can compare an immediate minion purchase with the unchanged row in a practice fight. It tries the recommendation first, then an eligible alternative. The label identifies the shop slot and any required sale. The new body goes last. Triples, Magnetic, hand summons, health purchases, unknown cards and purchases with no slot are excluded. Battlecry effects are omitted and flagged. These percentages describe one placement against the recorded opponent.

### P9 Opponent scenarios

The leaderboard highlights the next opponent when known. Tech and positioning suggestions use sightings at most three turns old. The growth scenario requires two sightings of the same opponent, at least three minions, equal board size, and a matching majority of base cards. The forecast projects a fraction of the observed rate of increase in board strength and caps the projected stat increase at 50%. A separate simulation estimates the chance of winning and, where health and damage data permit, elimination under this assumption. A candidate reorder is withheld if it fares materially worse in this scenario. Actual board history stays unchanged.

### P10 Match review

History → Тренер reviews the last ten matches with recorded turns. It counts distinct games and turns with an affordable unfrozen third copy, unused paid hero power, at least two gold left, or repeated rolls with no purchase and little remaining gold. Expand a match for the most relevant turns. Unused gold and the cost of one observed option per turn are separate totals. Alternatives are reconstructed from the last recorded options, without assuming a future shop, victory or avoidable loss. Missing balances are excluded. Available local logs can enrich older records without replacing results or duplicating matches.

### P11 HUD and performance

Choose Основной, Компакт or Крупный in Settings or Ctrl+Shift+E → Виджеты. Each profile keeps its own panel position, font, opacity, scale, label calibration, widget visibility, anchors and widths. The main layout inherits previous settings. The strategy and detailed combat controls change display only. Number keys still require the foreground game and no modifier.

The order worker cancels superseded searches and uses fixed-size candidate records. The HUD polls less frequently while both windows are hidden. In five local release runs of the full-row replacement test the median dropped from 0.24 s to 0.12 s. This measures a cancelled job followed by a complete search. It does not measure game FPS.

Across five local logs the planner replay covered 3,220 shop states. Of those, 370 had a recent opponent row, 110 displayed a purchase comparison and 31 met the growth scenario requirements. Counts describe snapshots and can include several states from one turn. The existing combat replay still matched 144 of 170 outcomes.

### Solo play assistance

1. The optional portrait labels show the tavern tier, known triples and the turn of the last sighting. Tribe and count refer to that snapshot. A tie shows total cards. Далее uses NEXT_OPPONENT_PLAYER_ID. The orange ! is a rough warning when a snapshot no more than two turns old exceeds the current board's estimated strength by over 40%. Shield (Щ), Taunt (П), Reborn (В) and Venomous (Я) come from combat tags. Portrait labels are hidden on collisions.
2. Tab 1 shows the next step. Tab 3 and the desktop Match page show the projected sequence and remaining gold. Re-evaluation uses the current shop, known prices, hand capacity, copies and playable currency. Purchases remain in hand. Leveling, ordinary purchases, selected buff spells and known gold effects may lead to more steps. Sale proceeds use the logged value or a known price and are included in the purchase budget. A refresh, random effect, sale, hero power, triple or hand play ends the projection. The plan updates when game options change.
3. The optional counters use the latest local player and enchantment values for free rolls, next-turn extra gold, Tavern spell bonuses, Blood Gem bonuses, shop buffs, Undead Attack and supported Beast buffs. Active bonuses appear under the HUD resources on Match and Turn during recruitment. There is no separate counter over the in-game coins. The game engine's MAXRESOURCES value is not interpreted as spendable gold.
4. The game provides the card browser. Local card data is still used for templates, lobby filters, rules and previews.
5. A gold drag label shows the minion's current attack and health (or slot) and the direction of movement. A blue label marks the insertion gap. If one label would overlap another widget, a single instruction appears where space permits. Tab 3 gives the name, original slot, destination and reason. An inward move is relative to the original row before dragging. The position widget can be disabled independently. Rules consider cleave, shields, Taunt, Venomous, Reborn, build priorities and space for Deathrattle summons. In particular, Deflect-o-Bot should attack before Cord Puller's Microbot can restore its shield. Ambiguous boards and several adjacency-dependent effects suppress the advice. The opponent may have changed their board since the recorded turn.

### P1 decision assistance

- Hand advice distinguishes a legal play from a useful play. With a free slot, Flighty Scout stays in hand to summon a copy at combat start (double stats for golden). Free-Flying Feathermane stays in hand when a friendly Beast or All-type minion is present. The reminder yields to a different useful play, purchase or freeze.

- On tab 3, compare the current or pinned composition with a qualifying alternative. The panel counts distinct core cards on the board, shared pieces, displaced pieces and a currently affordable card. Hero-aware ordering breaks ties. A suggested pivot never changes a pin.
- Selling to replace a minion requires both a confirmed sell action and a replacement. The app protects pinned cards, tracked combat abilities, pairs in hand or on the board, golden cards, build pieces, persistent engines and cards without catalogue descriptions. Small minions with a one-time Battlecry are eligible through tier 4. Their text indicates the kind of effect, not the exact events that have fired.
- During a card choice, supported minions and known spells can receive a top pick and reason. The rules consider triples, missing core cards, synergy, pairs, Magnetic targets, stats, the hero and available minion data. Unknown effects and unrelated selection types can have no recommendation. Timewarp retains its separate Chronum plan.
- Discover tips appear below the cards for centered rows of two to four options. The green recommendation repeats the panel pick. Other cards can show short tags such as Pair or Triple. Practice mode keeps these hints hidden until you press 3. Toggle them under **Настройки → Метки → Советы под картами раскопки**. The initial positions are estimates. During a choice, use Ctrl+Shift+E to adjust the center, height and spacing independently of the shop.
- A counter suggestion uses only the next opponent's last recorded board, up to three turns old. It names the observed turn and identifies an available slot where possible. Shields, Reborn, large unshielded targets and grouped targets behind Taunt have separate rules. The area damage suggestion checks the player's own shields and health. A historical observation cannot guarantee the opponent still has that board.

### P2 board and turn advice

- For any active local hero power, an explicit insufficient-gold response and a known live cost can prompt one or two sales. A sale can also appear as an alternative to a purchase. The planner prefers one sale, checks legal sell targets and counts ordinary sales as one gold. It uses a logged sale value when present and knows Freedealing Gambler sells for three. A free refresh or enough playable currency prevents this suggestion. The HUD gives slot numbers from right to left so the second slot stays stable.
- The estimated loss is capped at 20% of visible board strength with at least two minions remaining. Two sales or a threatening opponent lower the cap to 12%. A single normal Sellemental can be recycled for a 3/3 Water Droplet with room in hand and on the board. Embrace Your Rage also needs room for its combat summon. These heuristics do not simulate every power or sell trigger.
- When a rejected power omits targets, the planner reuses target evidence from the same power and turn, checking that a target remains on the same side. Without target information it avoids emptying the board for an unknown power. The sale is a funding suggestion only. The button is recommended after the log confirms that the power is available. Exhausted powers cannot trigger a sale.

- When positioning a summon build, keep Thundering Abomination and Catacomb Crasher behind the triggering Deathrattles. A full board can be valuable when excess summons give buffs. Known Undead summoners are moved ahead of their recipients when necessary. The HUD skips the drag marker for an already suitable opening. Card IDs cover both normal and golden variants even without composition data.

- On a full board, a sale needs a legal, unprotected replacement candidate and a measurable improvement. Pairs and core cards can be held in reserve. A sale to pay for a triple is a separate economy decision. Hover over a shop minion for the comparison. The displayed attack/health deltas use visible stats before Battlecries or other triggers.
- The internal estimate for a minion with attack A and health H is (A+H)/2 + sqrt(A*H), plus limited allowances for Divine Shield and Reborn. Replacements require at least 1.5 points and a 15% improvement over the outgoing minion. The estimate cannot predict a fight, summons, Venomous trades or triggered abilities. Missing stats suppress numerical comparisons.
- Tab 3 and the desktop Match view compare the board to a known next opponent from the last two turns. They also show the number of recent opponents with at least three of the chosen tribe, among snapshots with three or more minions of known tribes from the last three turns. This is a sample of last sightings, not the entire lobby.
- The two-turn estimate assumes the same board and counts supported, fixed end-of-turn effects only. It accounts for Drakkari, reports Felfire Conjurer spell scaling separately and skips uncertain future events. On boards of six or seven, a proposed pivot is suppressed if old-only core pieces represent 35% or more of estimated strength or their contribution cannot be assessed.
- Where an alternative is legal, the detailed view compares two sequences from the same initial budget and shows gold remaining after each known sequence. Unknown outcomes stop projections. The calculation does not exhaustively search every possible turn.

### P3 Solo battle model

- During combat, the HUD uses both rows as observed at the first minion attack. It locks in the observed attacker and samples targets from that point. The estimate is cached until the inputs change. With client playback events in Power.log, the app keeps the first attack snapshot on screen through the combat animation, even when server options for the next shop are already available. The trainer records server events separately. During recruitment, the desktop Match page can show a separate practice fight against the next opponent's last recorded row, at most three turns old. Enable the odds setting to see percentages. The opponent setting controls board previews and encounter history.
- Each estimate uses 1,024 deterministic trials. The three percentages are simulated wins, draws and losses. Damage is averaged across all trials, including draws. A lethal requires damage to reach health plus armor after the logged damage cap. A dash means a quantity is unknown. Incomplete or inconsistent rows suppress the estimate.
- The P7 section describes supported effects, background positioning search, evidence requirements and replay results. Hidden cards and unobserved actions remain uncertain even at rounded 0% and 100%.

### Window bounds and input

The egui HUD is permanently clipped to a compact rectangle (limited to 640 by 800 physical pixels and a fraction of the game client). Each card/action label is a separate small GDI-rendered layered popup with opaque content and color-keyed rounded corners, non-activating and click-through. No shop label can be larger than 360 by 100 pixels. The native test verifies the actual hidden Win32 marker rectangle, its input styles, and rejection of an oversized label. If native rendering fails, the application hides the labels, disables that optional setting and retains the compact HUD. Live game rendering still needs verification.
