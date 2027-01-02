# Rollbert guide

[Quick start](README.md) | [Controls](#start) | [Development](#development) | [Combat simulator](#p7-solo-combat-simulator) | [Replay analysis](#offline-hsreplay-import-and-divergence-analysis)

Local, experimental Windows companion for Solo Hearthstone Battlegrounds. It reads the game's ordinary `Power.log` and displays a separate native overlay with an optional companion window. It does not inject code, read game memory, or perform game actions.

## Language

Open **Настройки → Основные → Язык** or **Settings → General → Language** to switch between Russian and English. The choice applies to the desktop window, overlay, card previews and match reviews. On first launch, Rollbert uses Russian if Windows is displayed in Russian and English otherwise. Setup and the uninstaller follow the same rule and have an **EN/RU** button. Updates keep the language saved in your settings. The language is shared across layout profiles. Custom notes and template names stay as written. Missing catalogue entries keep their source names.

## Start

1. Close any previous overlay with `Ctrl+Shift+Q` (otherwise the global shortcuts conflict).
2. Run [rollbert-setup.exe](https://github.com/imdemur/rollbert/releases/latest/download/rollbert-setup.exe). Choose the installation folder and shortcuts. The [Windows download page](https://imdemur.github.io/rollbert/en/#install) includes the SHA-256 checksum.
3. Leave **Enable Hearthstone Power.log and remove the size limit** checked and click **Next → Install → Finish**. Setup configures logging even if **Launch Rollbert** is unchecked. Clear the logging checkbox to skip both changes. If Hearthstone is open, finish your match and restart the game. Start a Solo Battlegrounds match.

   Setup enables verbose logging in the `[Power]` section of `%LOCALAPPDATA%\Blizzard\Hearthstone\log.config`. It sets `FileSizeLimit.Int=-1` under `[Log]` in `client.config` next to `Hearthstone.exe`. The size setting applies to that game installation and logs can grow over long sessions. Setup saves a `.rollbert-*.bak` copy beside each existing file it changes. Reinstalling with the same settings creates no extra backups.

   Windows may request administrator permission to change the game folder. If setup cannot find Hearthstone or write `client.config`, the final screen reports that the limit could not be removed. Run setup again once the game is installed and the folder is writable. The **Enable Power.log** button on the **Match** tab only configures `log.config`.

4. Automatic local Windows OCR reads the five tribes below **Choose a Hero** on the top-center banner using magnified crops. If that fails, hover over Bob's deck on the right during the match until the tooltip is recognized (keep it visible for a few seconds). The **Match** tab shows whether a race was recognized by OCR or set manually. English and Russian Windows OCR language packs are supported; manual corrections remain available.

If a game is underway and Rollbert is still waiting, press `Ctrl+Shift+M` and open **Match**. Rollbert opens this tab at startup when logging needs setup. Clicking the connection indicator also opens it. After enabling logging, fully quit Hearthstone and relaunch it before your next game. Duos are unsupported. If a new Solo match still goes undetected, check **Match** for the connection message and the left sidebar above the connection indicator for the app version.

A build pinned before the match appears on **Match** and in the in-game panel while Rollbert waits for events. The in-game preview requires the **Build** widget. Shop matches and board progress begin when the Tavern data arrives.

| Shortcut | Action |
|---|---|
| Ctrl+Shift+O | Show or hide the in-game overlay. While waiting for a Solo match, show the connection status in Hearthstone. |
| Ctrl+Shift+E | Toggle overlay editing; drag to reposition |
| Ctrl+Shift+R | Reset anchor, opacity, panel and text scale, and label positions |
| Ctrl+Shift+M | Open or bring desktop companion to the foreground; hide it when focused |
| Ctrl+Shift+Q | Quit application |
| 1 | Match HUD (hero stats / recruit / combat) |
| 2 | Visual build guides; press again to cycle pages |
| 3 | Plan, projected actions and budget |
| 4 | Sale review by board slot |

Number keys work without modifiers while Hearthstone is foregrounded and the transparent overlay is enabled. They are observed without consuming game input, so typing in the game can also change the HUD tab. During overlay edit mode the tabs can be clicked instead. Press **2** again to cycle through builds. The regular tavern compares up to three builds per page. The reference list outside recruitment fits up to six. Both respect confirmed lobby exclusions.

Preferences are stored in `%LOCALAPPDATA%\hs-bg-overlay\settings.json`; hero statistics and card aliases are cached locally. Opponent previews and manual lobby-race confirmations reset on each new game. After a Solo reconnect within the same log, a confirmed hero choice and prior observations can be recovered when the build, game seed, local player, hero entity, hero card and turn progression agree. Pending legal actions are always read anew. Personal history stays in `%LOCALAPPDATA%\hs-bg-overlay\history-v1.json`. By default, closing the companion window leaves the overlay running.

Match shows the first action. The refresh heading gives the free count or a spending limit that includes the current refresh and preserves the displayed reserve. Plan lists the next steps and skips shop targets already shown. In Builds, a check mark means the minion is on your board. In Sale, a lock marks a protected minion. The columns show gold gained and the minion’s share of board strength. Hover over a row for the reason.

History → Тренер opens a local turn review using recorded actions, with no account, subscription or AI service.

### Power.log retention

Rollbert keeps old Power.log files unless you turn on **Настройки → Дополнительно → Удалять старые Power.log через 3 суток** (**Settings → Advanced → Delete old Power.log files after 3 days**). Versions up to 0.4.48 had this on by default, so turn it on again after updating if you want it.

With the option on, Rollbert checks past sessions when it connects to a new Power.log and once per hour while connected. After history has been imported and saved, it removes only archived Power.log files last modified **more than 72 hours ago**. It skips the active session, locked files, and files whose size has changed since import. Session directories, other logs, saved matches and combat recordings are kept.

Leave it off if you need the raw files for another tracker or replay analysis. Cleanup does not change the active log size limit.

### Error log

Rollbert writes startup, network, file and crash errors to `%LOCALAPPDATA%\hs-bg-overlay\rollbert.log`. Open the folder with **Настройки → Дополнительно → Открыть папку с логом ошибок** (**Settings → Advanced → Open error log folder**) and attach the file to a [bug report](https://github.com/imdemur/rollbert/issues/new). The log stays on your PC and leaves out Power.log lines, but error messages may contain file paths with your Windows username. At 512 KB it is renamed to `rollbert.old.log`, replacing the previous copy. Identical errors are recorded once an hour.

### Uninstall Rollbert

Quit with **Ctrl+Shift+Q**. In Windows, open **Settings → Apps → Installed apps → Rollbert → Uninstall**. You can also run `rollbert-uninstall.exe` in the installation folder. This option is available after installing a wizard build that includes the uninstaller.

The two boxes are checked by default. Leave them checked to keep settings and profiles, match history and combat records for the next installation. Clear either box to delete that group permanently. Rollbert asks for confirmation before deleting personal data. Removing the application also removes its shortcuts, cache and error log. The uninstaller leaves unrelated files, older installations and Hearthstone files alone.

### Closing the window

In **Settings → General → When closing the window**, select **Minimize to tray** (default) or **Quit Rollbert**. This choice applies across profiles. Minimizing to the tray keeps the overlay active and requests a Windows notification. Click the notification or tray icon to reopen the companion, or press **Ctrl+Shift+M**. Right-click the tray icon and choose **Quit** to exit completely. **Ctrl+Shift+Q** also exits. If Windows cannot register the icon, closing the window exits the app.

## Desktop companion

The companion opens on **Мета сборок**. Its sidebar collapses automatically below 820 logical pixels. Use the bottom arrow on wider windows to collapse or expand it manually. The grid/list choice and sidebar preference are saved locally.

- Search by composition, minion type or card name in either language. Tier filters apply after the lobby exclusions. Click a row or tile for the core, available support cards and transition criteria.
- Early in recruitment, **Builds** and **Match** can suggest a build from one core minion you own or can afford. The suggestion favors distinct core cards on your board and in hand, then purchases that fit your gold and hand space. For a dedicated tribe power, early suggestions require a matching build.
- With at least four minions of one established type, **Match** can suggest a single-type build before you own its core. A hybrid guide needs evidence for the other type on your board. For example, Sky Admiral Rogers alone won’t steer a Pirate board toward Undead. Use **Pin build** to keep your own choice across rerolls.
- Once you have four minions, the suggested or pinned build can show up to two missing core or support minions. The footer lists shop slots first, then cards at your tavern tier or below, and shows the tier for future targets. It skips cards on your board, in hand or unavailable in the lobby.
- The star pins or unpins a build independently of expanding the row. Shop highlights follow a manual pin first, then the current suggestion.
- **Матч** displays the tavern and the board in slot order. Hover over a portrait to inspect its name and available stats. Expand **История встреч** for recorded boards.
- The companion requests visible card art by card ID from the HearthstoneJSON 256px JPEG endpoint. It sends no player details, OCR images or log files. Cached portraits are stored in `%LOCALAPPDATA%\hs-bg-overlay\cache\portraits`. Failed or unidentified art uses initials and the original name in the tooltip. Three background workers share a bounded queue and the GPU cache retains up to 128 portraits at 224 × 224 pixels.

## Contextual HUD

During recruitment, **Match** and **Plan** flag minions with an available **Activate** ability. The reminder shows the board slot and current gold cost. When the catalogue has the ability text, hover the row to read it or check the desktop companion. Some abilities require discarding a card or sacrificing a minion.

During recruitment, press **2** to compare builds. The suggestion leads the list. Guides that fit your established board and already have a core minion in play get priority. Within each group, builds are ordered by distinct core cards you own, then by how many missing pieces you can afford together. The count includes the board and hand. Shop offers and temporary substitutes are separate. A shared offer shows the shop slot and price when known. Hover a title for strategy or a portrait for card details.

Click the **star** to open a pinned guide with a checklist, shop targets and strategy. A suggested switch leaves your pin in place. Press **2** again to browse the other builds and star one to switch. Click the filled star to return to comparison. Only the stars take clicks during normal play. A star over a shop card marks a core match even without a pin. The buy recommendation still depends on the action planner. The panel reserves the bottom 10% of the client for game controls. See [placement and interaction notes](HUD_BUILD_PLACEMENT.md).

**Возвращаться на «Матч»** (**Return to Match**) is on by default in **Settings → General**. The Match page focuses on the current decision, from hero selection through recruitment, Discover, Timewarp, combat and the final result. The number keys still work while the game is focused. Press **1** to return to the automatic view, **2** for builds, **3** for details or the turn plan and **4** for sales in the tavern. In practice mode, **3** reveals advice for the current decision.

A manual page stays open during rerolls and purchases. The HUD returns to Match on a new phase, a new Discover choice or a new recruitment turn. Waiting for log updates does not reset it. All four pages share the same tab bar. Turn off **Возвращаться на «Матч»** to switch pages manually. With automatic hints, hero ratings appear above the portraits and Discover advice below the cards. The side panel explains the recommended hero or Discover pick. Press **3** to compare all offers and **1** to return to the recommendation. Combat shows the odds bar when available. Press **3** for details. Hovering a shop card keeps the recommendation, shop labels and pinned build visible. Pivot and positioning widgets stay hidden while inspecting a card.

The panel keeps your selected scale during play. It uses a free side margin when possible. If neither margin is wide enough, it stays on the chosen side and may overlap the playfield. Press **Ctrl+Shift+E** to move or resize it. Very small game windows can still limit its size or show a short hint instead. Use **Ctrl+Shift+M** for the full companion. Widgets prefer free space outside the leaderboard, timer, tavern, board, hand and gold. They can shrink or disappear when space is tight. Geometry is estimated from client size and log slots, so alternate game layouts and custom calibration can still cause overlap.

## Local coach and custom builds

- In the tavern the four tabs share a turn number. **1 Матч** shows the tavern tier and gold when known, one action, its cost, the remaining gold and a short reason when available. Hover for a second reason. The footer shows your board count and a suggested or pinned build. Click the star to pin or unpin it. **2 Сборки** keeps strategy and card text on hover. **3 План** compares the recommended sequence with an alternative when available. **4 Продажа** tells you whether to sell, what the sale enables and which pairs to keep. Open **Match** in the companion for the full breakdown.
- The paid refresh limit includes the proposed refresh and keeps enough gold for a minion at the observed shop price. Rollbert recalculates after each refresh. With 4 gold, a refresh costing 1 and a minion price of 3, **Последний ролл** means one refresh is affordable while preserving the purchase. Free refreshes and cheap spell searches have separate labels. Missing or mixed minion prices suppress the paid limit.
- After the first observed attack, the top strip shows the fight number and win/draw/loss probabilities. Average damage dealt is calculated over wins and average damage taken over losses. **Летал за бой** shows the chance of knocking out the opponent on the left and your own elimination risk on the right, both across the entire fight. A range accounts for surviving minions with unknown tiers. A dash marks unavailable data and ≈ flags a preliminary result, an early stop or incomplete effect coverage. The strip hides while space is too tight or the opponent preview overlaps it.
- During the next recruitment turn, a smaller strip shows the previous fight number and win, draw and loss percentages. This is on by default for new settings. To hide it, turn off **Настройки → Бой → Проценты прошлого боя в таверне** (**Settings → Combat → Previous fight percentages in the Tavern**). The main forecast switch controls both views.
- The pinned build counter includes distinct core cards on the board or in hand. Shop offers and substitutes are separate. A star identifies a core card. **Buy** and **Hold** identify the planner’s current purchase.
- During recruitment, **Fits my board** sorts lobby builds by owned core cards and then by missing cards you can buy together with the current gold and free hand slots. **In lobby** applies known lobby exclusions. **All builds** ignores those exclusions for browsing only. Search suggests single-letter corrections and accepts Russian nicknames such as `мехи` and `мурлы`.
- After a match, expand **Review turn** in Match or History → Coach to see the recorded actions and available details for the highlighted turn. This requires a recorded option with a known affordable price.
- Browse the card pool in the game. The custom build editor supports searching for a purpose such as `снять щиты`. The Russian card catalogue comes from the same numbered HearthstoneJSON build. English remains the rules source.
- In **Мои сборки**, save selected cards, assign roles and select up to seven cards for the final board. Apply template markers explicitly. Import a BG1 code to preview and save a copy. Export includes the title and transition condition, with a separate checkbox for notes. Treat these fields as public when sharing the code.
- Turn on **Самопроверка** in Settings to hide tavern hints until you press 3. A changed shop hides them again. Hero selection is separate.
- **История → Тренер** uses local history. The coach stores up to three confirmed decisions per turn, with the pre-action board, costs and feasible single actions. It can compare buying, refreshing, upgrading and untargeted powers when supported by the log. It does not reconstruct a full multi-step recommendation, ranked feed or battle outcome for an old decision. The suggested topic needs two distinct games among the last ten with turn reviews. Comparison uses two separate ten-game groups and reports missing evidence. Only current, checkable rule records contribute to these ratios.
- The coach and sharing format need no external AI, key, account or subscription. Existing optional statistics, portraits and catalogues still use their data providers. Local rules and saved history work offline.

## What is available

- Hero selection shows average place, top four, first place and a local tier when enough results are available.
- Recruit state: turn, tavern level, gold, board and shop; the last valid board is frozen during combat.
- Opponent history: last observed board per player, based on the first logged attack. Start-of-combat effects may already have changed that board. No attack or missing opponent metadata means no confirmed snapshot.
- Lobby tribes: foreground-only OCR recognizes the five tribes on the hero-selection banner or the explicit available-race tooltip. It magnifies two focused image regions, validates five distinct supported tribes, checks the excluded list when visible, and requires agreement between the two differently processed crops or two consecutive captures in the same match. Recognition and manual corrections live in the companion Match tab. Manual selections take precedence. Shop observations never exclude a build. OCR can be disabled in settings.
- Build direction: the HUD looks for Tier 5–7 core or commitment minions from the current composition feed. A pinned or clearly established build constrains suggestions. Board cards take precedence over playable hand cards and prospective offers. The HUD shows matching offer slots or a missing target. 32 local rules cover high-tier minions and their synergies even without the composition feed. The matching local catalogue filters missing targets against the lobby. Local rules do not create or pin a meta build.
- Hand economy: Tavern Coin and Wealthy Bounty count only when the game reports a playable hand option. A projected purchase requires a known minion price rejected solely for lack of gold and a relevant target. The HUD shows how many spells to use before buying. The displayed gold balance always comes from the log.
- The Builds tab combines TavernCompass guides and Manacost strategies. Use the S/A/B/C/D filters to browse by combined strength. Open a build to see an example board when available, core cards, early picks, support and Timewarp options. The 27 bundled guides include a suggested point to commit, a development plan and a late-game goal. Expand Detailed strategy for more context. A confirmed ban excludes any build requiring that tribe, including two-tribe guides.
- During recruitment a green check marks a card on your board, a blue H marks a card in hand and a gold number identifies its shop slot. A shop number shows where to find the card even if you cannot afford it. The example board counts each copy separately. The core counter counts distinct cards on your board or in hand. For spells in hand, only confirmed playable spells are visible.
- Tavern action advice: a primary action (buy a minion, buy a known spell, level, or refresh) using prices and action availability from the local log. Leveling uses a conservative turn/board/health rule, not a combat prediction; if a minion is already out of reach, a paid refresh can instead leave at least one gold to search for a cheap spell. The advisor protects core cards and triples and flags a pair lost by a low-gold refresh. Echoing Roar highlights a friendly target, preferring the current build and Divine Shield. Known spells are evaluated by card ID, target availability, cost and board fit. Hasty Excavation can bridge a one-gold gap. The log must confirm a safe health purchase or a playable spell in hand and link the target minion to a purchase rejected solely for insufficient gold. The overlay updates the next step after each action. Other health costs remain separate from gold. Minion purchases use available TavernCompass and Manacost signals. No guarantee of optimal play.
- Timewarp Shop: automatically recognizes the local `BG34_BlackMarket` choice list and the alternate-tavern phase. Match and Action HUD pages show remaining Chronum, logged card costs, relative card performance, picks from the active guide and a suggested bundle within budget. The list refreshes after each selection, including when the engine still reports combat. Board tribe, triples, original hero context and limited verified second-power synergies affect ranking; unknown effects are not inferred. No gold upgrade or refresh recommendation is shown in this phase.
- Hero-aware ranking uses the hero ID, skin aliases and original power from the catalogue. It combines the global build rating, direct power synergies and sufficiently sampled hero results. The sample covers all available Solo ratings.
- Hero-aware actions: the hero's tavern curve may support or delay leveling while preserving affordability and health checks. A confirmed available original hero power may be recommended based on usage statistics or a verified early Cenarius rule. Changed powers disable original-power rules. Minion and known spell purchases include limited hero-specific bonuses; refresh budgeting uses confirmed minion prices. General advice is retained when data is unavailable. Bespoke power-effect rules are not exhaustive.

### Combining Solo statistics

Rollbert checks [Manacost](https://github.com/Manacost-Labs/api.kolodahearthstone.com/blob/main/docs/API.md) every ten minutes in the background. It requests public Solo snapshots for all ratings on the latest patch. Requests contain no player, offer or match information. The app checks the source, filters, timestamps and stale flag before using a snapshot. Updates must fall on or after the verified patch start and within the past 24 hours for minions and Timewarp, or 48 hours for other statistics. Manacost does not supply the exact client build in these statistics. Each failed section falls back independently. While waiting for a match, the Match tab shows whether statistics loaded. Minion and Timewarp hints show average placement to two decimal places. Lower is better. When both feeds cover a card, the displayed value gives equal weight to their averages. The recommendation score separately accounts for each feed’s baseline and sample size.

- **Hero offers** show one estimate per hero using the available sources. Manacost rates use the sum of the eight placement counts. Each source needs at least 20 results per hero. The weight for a source is n/(n+100), where n is its smallest sample across the offers. Rollbert normalizes these weights across qualifying sources and uses them for mean place, Top 4 and first place. If neither source covers the whole draft, individual results remain visible without a best-pick highlight. Tiers compare each source to its own baseline, 4.5 for complete lobbies and the sample-weighted hero average for Manacost.
- **Direct fallback** applies independently to minions and Timewarp. If Manacost marks a section stale, fails validation or is unreachable, Rollbert reads the [public Solo snapshot](https://static.zerotoheroes.com/api/bgs/card-stats/mmr-100/last-patch/overview-from-hourly.gz.json) once for the missing sections. Timewarp uses the [card reference](https://static.zerotoheroes.com/data/cards/cards_enUS.gz.json) to identify eligible cards by the `BACON_TIMEWARPED` tag. Only the resulting IDs and fetch time are cached for up to 24 hours per client build. The requests contain no match data. Rollbert checks Manacost again at the next refresh. Only one of the two copies contributes to each score. If neither is usable, available TavernCompass results still apply.
- **Minions** use the difference between the comparison and played groups on the current turn. Each group needs 100 observations. The local catalogue must match the card and any known tier. The shop averages the two providers’ scores after limiting each score and adjusting for sample size.
- **Timewarp** requires at least 100 observations per card from Manacost or the direct snapshot. This score compares each card to the sample-weighted average of eligible Timewarp cards. The TavernCompass score uses 4.5. When both are available their scores have equal weight. Counts stay separate because the populations may overlap.
- **Builds** require a fresh Manacost Solo summary for the exact archetype with at least 100 observations. Current strategy definitions supply a power level. Expanded builds show average placement when available.
- **Older definitions** can describe active archetypes. For patch 37.2, four definitions tagged 251952 were checked against recent example boards (APM Murlocs, Living Azerite, Tea Set and Eclectic Musician). They require the verified key cards and a fresh summary. Rollbert estimates their grades from placement data and ignores their old power levels. It compares current average placement with the sample-weighted mean of eligible archetypes, adds 40 neutral observations and applies the TavernCompass grade thresholds. The estimate describes the broader archetype named in the details. Other old definitions stay hidden.
- **Matching** uses card IDs and required tribes. Within a source, guides with the same required tribes and identical cores or full example boards appear once. Across sources, each build must be the other’s unique best match. Ordinarily they must share at least two core cards covering half of each core, or share a core card and cover 60% of each core when support cards count. With at least three shared core cards, one extra tribe inferred from a Manacost card can be optional in the guide. Explicit requirements still apply. The four older definitions use their verified key cards. Living Azerite also requires the guide to cover the rest of the active core. Tied matches stay separate. A shared build keeps the TavernCompass plan and adds compatible Manacost support and Timewarp cards. Either catalogue can be used on its own.
- **Combined grades** give each available source one vote on the S/A/B/C/D scale. The mean rounds toward the weaker grade on a tie. S and B give A, while A and B give B. One grade stands on its own. If both grades are missing, Rollbert uses a provisional grade from the available TavernCompass observations. A dash means there is no grade and no matching observation.

### TavernCompass

The [community node](https://bg.lihan3238.com/api/v4/node.bin) supplies community games and guides. Rollbert reads the [v4 streams](https://github.com/lihan3238/TavernCompass/blob/main/docs/protocol.md) every ten minutes in the background. Rollbert reads these streams only from the configured node. It does not upload games or follow peers. The cache is under %LOCALAPPDATA%\hs-bg-overlay\cache. HSReplay supplies the current patch start and version. HearthstoneJSON supplies the catalogue, translations, hero powers and artwork.

- **Games** use up to eight packets. Only unique Solo lobbies with all eight placements and the matching client build count. Rollbert excludes the patch start day, future dates and records older than 27 days before the latest match. The latest match must be within two UTC calendar days. A different client build or unverified patch clears the report. The companion can preload the latest local catalogue before a match.
- **Hero placement** and **Timewarp** require 20 results. Repeated picks count once per game. A hero with fewer results gets a “Too few games” label above the portrait. Other ratings stay visible. The best-average highlight requires all offers to have results. On narrow screens the Match panel shrinks or collapses to keep the portraits and ratings clear. At 50 results a hero gets a local S/A/B/C/D estimate from the difference between average place and 4.5, shrunk toward zero with 40 neutral games.
- **Minion Δ** compares the first observation of a minion against boards without it on the same turn, separately for uploaders and opponents. It requires 100 observations and at least 100 comparison boards for each included group. Positive values mean better finishes. The estimate does not establish a causal effect.
- **Hero details** use the uploader’s tavern level by turn and up to 32 compressed action packets. Rollbert matches each usable action trace to a qualified lobby, hero, build and place. The local cache keeps only per-turn power use for these traces. Turns and tiers with 5–19 observations are labeled as small samples. At least 20 are required to influence advice. Tribe results require three matching minions on the last observed board from turn nine onward and 20 results for that hero and tribe.
- **Guides** come from the post stream. Rollbert includes Russian adaptations and English summaries of 27 published guides for 37.2. Each translation matches the normalized guide ID. The [format](https://github.com/lihan3238/TavernCompass/blob/main/docs/guide-format.md) permits both English and Chinese card names. Rollbert requires unambiguous core cards in its catalogue.
- **Translate new guides** is on by default in Settings → General. For compatible guides without a bundled translation, Rollbert sends public titles, timing and tips to [MyMemory](https://mymemory.translated.net/doc/spec.php) in the background. It requests Russian and English versions of Chinese text and keeps original English for English posts. It uses catalogue names for recognized cards. No API key is needed. Expanded guides label machine translations. Successful segments are cached locally by guide revision and language. Turning this off stops new requests and keeps the cache. A [daily quota](https://mymemory.translated.net/doc/usagelimits.php) or a network failure can delay new translations. The next refresh retries missing text. Card lists stay available.
- **Build tiers** use a local adaptation of the [TavernCompass method](https://github.com/lihan3238/TavernCompass/blob/main/docs/comp-rating.md). Players need at least two distinct core cards and 60% of the core at turns 6, 8, 10 or 12. Only the first qualifying turn per player and guide counts. Results are compared to other matched boards on that turn, with a hero adjustment, 14-day half-life and 40 neutral games. At 50 effective observations Rollbert assigns a grade from S through D. With 1–49 effective observations, the author’s rating or a Manacost grade takes precedence. If neither is available, the same calculation provides a provisional grade. Expanded builds mark provisional grades. The current-patch sample can differ from the site’s sample.

#### Guide credits

The [TavernCompass community](https://bg.lihan3238.com/) published the 27 guides. The cards and strategy notes have been localized, condensed and adapted for the overlay. The guides by **bf** with IDs **b46d132fd1c2** (Azerite Scholar) and **1449f3fc1f0a** (Demon Growth) are used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The other 25 are [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). For guides that require attribution, hover over the expanded build title to see the author, license and source ID. The bundled hero power lookup for older 258741 caches comes from [HearthstoneJSON](https://api.hearthstonejson.com/v1/258741/zhCN/cards.json).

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

The app requests public game packets, guides, patch metadata, card catalogues and card images. Hero comparisons run locally and raw log contents, player names and match IDs stay local. OCR captures the visible foreground Hearthstone client, processes focused top-center or right-side crops in memory through Windows OCR, and does not save or transmit screenshots or recognized text. The build is tested against Solo logs, not Duos, all reconnect scenarios, multi-monitor mixed DPI, or exclusive fullscreen. If the game truncates its log, the HUD stops presenting live state until the log can be read again.

Read the [log research](https://github.com/PeytonNowlin/Tavern-Lens/blob/main/docs/research/minion-pool-and-tribe-inference.md).

## In-game HUD and spatial labels

The four values at the top of the Match tab show turn, tavern tier, gold and effective health (including armor). The highlighted action includes its price, remaining budget and a portrait for a minion or spell. Hover details appear below the advice. Tiers are color-coded by badge, and a gold star marks a pinned build. HUD and companion use installed Windows fonts with built-in fallbacks.

The panel starts on the right with Russian controls and English card names where available. Settings control its anchor, opacity, text size, scale and hover details. Custom positions from earlier versions keep their left anchor. Ctrl+Shift+R restores the right anchor. Native marker fonts scale with their rectangles.

- **1 Матч** follows hero selection, waiting, recruitment, card selection, Timewarp, combat and results. When shopping ends, a positioning tip can replace the stop message if positioning is enabled. During combat the opponent's highest-attack minion includes its slot when known. The result stays for 15 seconds on this page. The companion keeps the last known board. With automatic hints off, switching phases preserves the selected tab.
- Hero plates use the slot positions from the log. The highlight reflects the lowest global average placement. Lobby tribe matches are displayed separately. A partial, unsupported or obscured set falls back to the side list.
- During hero selection **1 Матч** recommends the hero with the lowest average place among comparable offers. Heroes whose power depends on a type confirmed absent from this lobby are excluded from the recommendation. An unknown type does not exclude a hero. Ties at the displayed precision have no single winner. The blue alternative appears when another eligible hero reaches the top four more often.
- Hover a portrait or its rating for the Hero Power, confirmed types, up to two matching builds and their core minions. A turn-two tier is shown only if at least half of the sampled games reached that tier with at least 20 observations. If a dedicated type is missing or unconfirmed, Rollbert does not substitute unrelated builds. **Вариант лобби** marks a general option. You can confirm lobby types in the desktop Match page.
- Press **3 Обзор** for average place, Top 4 and first-place rates in the same order as the portraits. Underlines mark unique leaders for each metric. Press **1** to return. If the portrait labels cannot all be placed, the side panel keeps the comparison visible.
- **2 Сборки** paginates according to available height. In the companion, star a build to mark its core cards by ID. English names are a fallback when IDs are missing. Individual cards can also be pinned on the companion Match page during recruitment. Pins used in a match reset for the next match. A build starred between matches carries into the next game.
- **3 План** adds the action list, costs and more details. The alternative uses the same starting budget. Hovering over a slot reveals its details in the side panel while Hearthstone keeps mouse input.

Shop markers show the main purchase and its price, triples, pairs, core cards and pins. **Стол №4** identifies a target on your board. **В запас** means buying a card to hold in hand. When a sale, Coins or a freeze is needed, the label shows that step. Ordinary cards stay clear. The level and roll recommendations also get toolbar labels. Timewarp uses Chronum and a separate purchase plan.

With hover details enabled, point at an offer on **1 Матч** to see its cost, remaining gold, build fit and related cards. If the board is full, the panel shows a supported swap or flags the need for space. When both prices are known, it checks whether you can still afford the suggested first action after buying the hovered card. The estimate uses current prices and excludes future effects and income. Press **3 План** for the sequence and alternatives.

The default tavern geometry is measured against a 1920x1080 game view and scales by client height; it assumes a centered, equally spaced contiguous row. Ambiguous or incomplete slots, combat and open choices suppress tavern markers. The HUD stays click-through unless editing is explicitly enabled. Ctrl+Shift+E permits position and spacing calibration, and the Settings tab allows independent shop and Timewarp layouts. Timewarp labels are opt-in until calibrated on a real Timewarp view; the working ranked Timewarp list remains available regardless.

### Build plan and opponent history

- Star a build in **Мета сборок** or open it and press **Закрепить сборку**. The pinned title and **Открепить** stay above the list even when search filters hide the build or data is unavailable. The Plan tab and Match window list matching core offers in shop order. The green bar shows the share of core slots on the board, including accepted substitutes. Cards in hand or in the shop do not advance it. During recruitment the pinned strip counts distinct core slots filled on your board. Timewarped Sanctifier can fill the Surging Sanctifier slot as a marked substitute. This does not merge their triple identities or change build scores. Owned core minions in hand appear separately, even on a full board. The denominator is the size of the published core. Each portrait has a name and status. Gold means missing, blue shows the shop slot green means on the board and purple means in hand. A shop card counts once played. Hover a portrait or its caption to see the art, tier, keywords, tribe and stats or spell price. Keep the pointer there for 300 ms to reveal the effect beside the card or below it when space is tight. Moving to another card restarts the delay. The build browser and Match page use the same preview. If the matching HearthstoneJSON catalogue is unavailable, the preview falls back to art and name. A packaged bg-names-<build>.json next to the executable can supply the matching catalogue offline. The preview stays click-through and hides when you move away or edit the layout. The strip shows up to seven cards, prioritizing shop offers and missing cards for larger cores. The Match page shows the full list with hover previews.
- With no pin, the planner detects Menagerie (Солянка) on boards of at least five minions with four different known types and one payoff, or three types and two distinct payoffs. It recognizes Mantid Queen, Eclectic Musician, The Last One Standing and Gatekeeper Amalgam. Repeated types and All do not add extra types. A pair of Dragons or a single Mech target does not trigger tribe or Magnetic recommendations in this plan. Compatible targeted buffs highlight Gatekeeper Amalgam by board slot.
- Purchase advice follows the starred build when eligible. Without a pin it looks for two distinct core cards on the board, or a core card and a separate commitment card. In a tie or without matching builds, a unique leading tribe with at least three minions can guide purchases. A shop offer alone cannot change the plan. A hero bonus can break a tie between aligned minions. Off-plan cards need independent value, such as a pair, triple or Venomous. Magnetic alone does not justify a purchase outside an established Mech plan. Timewarp still considers its own statistics and Chronum budget.
- The companion Match page shows the next target, a possible transition and a positioning hint when available. A transition needs two distinct core cards or one plus an affordable offer or a separate commitment card. Lobby filters and hero ranking apply. The suggestion only replaces your pin if you select it. **3 План** shows the current and suggested rows. The advice uses positioning rules. When odds are enabled, a complete practice simulation can add a win comparison for that exact order against the recorded opponent. The turn shown is when you last saw their board.
- In the companion, open **Матч → История встреч** and expand **Прошлые встречи** to compare earlier boards for the same opponent. Each snapshot is taken at the first confirmed attack. The combat widget shows that snapshot for the current encounter. A fight without a confirmed attack may be absent.
- **1 Матч** shows the next hero, known tavern tier, triples and the turn when the board was last recorded. A specific threat and the corresponding move share one panel. The shop can mark an offer that counters a recent threat, such as **Против щитов**. A blue label identifies an option. A green label with a price marks the recommended purchase. The opponent panel yields to shop inspection and is hidden in minimal help mode.
- Hover over a portrait in the left-hand Solo leaderboard to see the last recorded board in slot order, with stats and effects. The preview sits at the top center, just below the forecast when visible. If there is too little room for a row of cards, the preview can use a vertical list in a side margin. **Новое** marks additional copies compared with the previous encounter. Changes are omitted when card IDs are incomplete. **Триплет** identifies a golden card ID, regardless of how it became golden. The naturally golden Aureate Laureate is marked **Золотая**. The player's total triples can include minions no longer on that board. The overlay matches each row to the player ID in Power.log. Your own row and unresolved positions show nothing. An unseen opponent has no snapshot yet. The click-through preview follows the opponent display setting and the **Соперник** widget setting.
- In **Настройки → Виджеты**, or **Ctrl+Shift+E → Виджеты**, select a widget and drag on the map. Visibility and position are saved independently for each widget. Ctrl+Shift+R resets positions. Windows remain click-through. They move aside or hide if space is occupied by the panel or shop labels. Clients smaller than 680 × 420 physical pixels use only the standard HUD and labels.

### P4 personal history

Open **История** in the desktop window. Connecting to the game's log folder also imports older Solo sessions in the background. A confirmed hero selection, a tavern snapshot and the final game-complete event are required. The session and the recorded start time identify a match. Incomplete logs and mid-game spectator sessions can be skipped. All local accounts using the same Windows profile and game log folder share this history.

Choose **Сегодня** (Today), **7 дней** (7 days) or **Всё время** (All time). The seven-day range includes today and the previous six calendar days by the Windows clock. Matches without a known date appear under All time. Unknown placements count toward total games and are excluded from mean placement, best finish and top-four rate.

- **Партии** shows hero, placement, composition, time, final turn and tavern tier. Choose **Показать стол** to see the last recorded board. Hover over a card for effects. **Разобрать партию** opens the recorded turns. Gold numbers flag turns worth reviewing. The last tavern options before combat supply the remaining gold and available actions. Gaps in the log can leave some values unknown.
- **Самопроверка** shows the board and available actions at the time of a recorded decision. Choose an action to compare its cost, remaining gold and effect with the play from the match. Matching choices appear once. Open **Сравнить другие варианты** to try an alternative or **Выбрать заново** to repeat the exercise. **Все ходы и действия** lists recorded purchases, sales, refreshes, tavern upgrades and hero power activations.
- **Герои** and **Сборки** show games, mean placement, top-four rate, wins and best finish. Open the game count to see the matching games. A unique best match with at least two different core cards identifies a build. Otherwise the board's dominant tribe or mixed strategy is shown where possible. The build list shows matching core cards when available and a sample board otherwise.
- **Тренер** counts distinct games with recurring situations. Select one session goal and open an example turn to review the decision. Saving resources or skipping an action can be intentional. Practice uses recorded options and does not predict what would have happened.

### P5 Windows distribution and automatic updates

The Windows workflow builds and tests one installer, `rollbert-setup.exe`. Pull requests to `main` get a seven-day test artifact. Only a push to `main` publishes a stable GitHub Release. The workflow adds the Actions run number to the patch component of the base version in Cargo.toml. Pull requests can leave gaps. Reruns keep the original version. Increase the minor or major component to start a new series. Only the runner's disposable checkout gets the generated version in Cargo.toml and Cargo.lock.

The companion checks GitHub at startup and every six hours. The left sidebar keeps the installed version and update controls above the game connection indicator on every tab. Click the version to open GitHub Releases. Choose **Проверить** (**Check now**) or the refresh button in the collapsed sidebar to check manually. When an update is available, Rollbert downloads it in the background and verifies its size and SHA-256 digest. Click **Перезапуск** (**Restart**) to apply it and reopen the companion. **Позже** (**Later**) keeps the restart button in the sidebar. In the collapsed sidebar, click the up arrow to open the restart menu. Rollbert waits for your confirmation even during a match.

Restart updates use the registered Windows installation folder and preserve shortcuts. The updater verifies the embedded client and refuses downgrades. Older clients still use **Открыть мастер установки** (**Open installer**) for the first upgrade. Unregistered copies and legacy launcher installations may also need the wizard.

Setup remembers the Power.log checkbox. After a successful restart update, Rollbert removes the size limit in `client.config` if you selected that option. With an older installer that saved no choice, Rollbert checks for `FilePrinting=true` in the `[Power]` section of `log.config`. The updater leaves `log.config` untouched. It backs up `client.config` only when a change is needed. If Windows denies access or you decline the permission prompt, Rollbert still restarts. After a change, restart Hearthstone after your match if it was open.

The public installer defaults to `%LOCALAPPDATA%\Programs\Rollbert`.

CI extracts only the checksum-pinned card catalogue from the public 0.4.1 ZIP and builds both executables from source. To refresh the catalogue, update the source, filename and checksum in `tools/windows_release.py`. Publication checks the uploaded asset digest before making the draft public. A slower older build can publish its own release without taking Latest from a newer build.

The Windows job also renders a sample match in Russian and English using the client's own HUD. It loads five public portraits and does not capture the desktop or player data. The PR artifact includes both JPEGs and their panel coordinates. On main the workflow attaches the JPEGs beside the installer and writes the coordinates into an `hsbg-preview-v1` HTML comment in the release notes. Keep the comment when editing release notes. The landing page uses its bundled screenshots if the metadata or images are unavailable.

Preview export errors fail the PR check. On main an export error reports a warning and permits publication of the installer without screenshots. A mismatch during upload verification keeps the release private.

Run `.\tools\publish.ps1` to build and test a local wizard using the launcher. It writes `target/dist/standalone/rollbert-setup.exe` and stages the automatic updater files under `target/dist/current`. Supply `-Catalogue <path-to-bg-names-BUILD.json>` to override the catalogue. CI additionally passes `-BuildNumber` to build the direct installer with in-app updates.

The game build selects the exact card catalogue. The separate catalogue worker looks in the cache and package, then fetches the matching HearthstoneJSON build and retries missing builds after a minute. The planner responds immediately to log and pin changes, with up to one second for background hero data.

### P6 turn planning

In the regular tavern, **1 Матч** shows only the opening action. **3 План** compares two routes from the same starting gold. The green card shows the recommendation. A blue card appears when the planner has a distinct alternative. Each card shows up to three action rows, the resulting tavern tier, purchases and gold left after the displayed steps. Health costs are marked separately. After the first purchase, follow card names because shop slots can shift. The panel recalculates from live game options. Shop markers use the same opening as the recommendation.

The search compares eligible purchases, refreshes, tavern upgrades and hero powers from the same budget at each step. The detailed panel ranks the best opening per action type by the projected sequence and shows its first cost and immediate remaining gold. A sale can fund a power only through a confirmed safe sale. A legal power with an unknown benefit can be shown without a rank. The planner uses known power rules and matching turn and tier usage data for the original hero power. Usage is a heuristic. Scores do not predict win probability.

Triples, core purchases and mandatory hand actions retain priority. Purchases reserve board space and hand capacity until a supported play releases that capacity. Refresh value depends on the remaining purchasing budget, board development, build commitment and opponent threat. A refresh, random effect, hero power or triple ends the projection. Search memoizes equivalent states and falls back to the usual action sequence if it hits the 128-state budget.

### P6.3 sale review

Press **4** during recruitment to check the first step of your turn plan. A sale shows the board slot, the next action, the gold available and the immediate change to your board. If the plan needs no sale yet, you may see a possible replacement in case you need space later. The panel groups pairs by board slot and includes matching copies in hand. When there are no pairs, it can show other important minions to keep. Press **3** to return to the turn plan.

The desktop Match view lists every board slot below the plan. Each row shows the estimated gold return and the minion’s share of the current visible board strength before replacement. Missing stats leave the percentage unknown. Only sales in the current first action are highlighted in green.

The planner checks legal sale targets and protects pairs, golden cards, pins, build pieces, counters, combat effects and persistent engines. It weighs immediate power lost, supported end-of-turn buffs, one-time Battlecries, sale proceeds and known token returns. On a full board an otherwise eligible body over the early stat cap can be considered at up to 5% of total visible strength (3% under threat). This exception requires complete stats and excludes minions that return a known token. A tribe match alone permits a direct full-board upgrade to the same tribe. The replacement must improve the board after accounting for lost scaling. A triple can justify selling to fund the purchase. A returned minion counts toward a hero power plan only when it fits. It cannot occupy a slot that is reserved for a replacement. Live sale values override defaults. Ordinary sales default to one gold and Freedealing Gambler defaults to three. Conditional bonuses require log evidence.

### P6.4 Multi-step economy

The turn plan can sell a low-impact minion, buy and play Shell Collector, spend its Tavern Coin and then buy another minion. It can combine known resources to fund a purchase, a tavern upgrade or a rated hero power. The detailed view shows the income and balance. A rejected action becomes a projected option only when the log identifies a gold shortfall and the simulated budget covers the price. Live options are checked again after each action.

The planner compares keeping a purchase with playing and selling it immediately. With 5 gold, buying Zoatroid costs 3 and selling it gives 1 back. That leaves 3 for Wisdom of Ancients and puts a 1/1 Tentacle in hand. Play the Tentacle separately. Sellemental and Smoldering Gardener work similarly. Alleycat, Murloc Tidehunter, Museum Mummy and Grim Necromancer need board space for their summons before the sale.

Supported sources include Tavern Coin, The Unlimited Coin, Wealthy Bounty, Corrupted Coin, Fresh Tab, Timewarped Strike Oil, Hasty Excavation, normal and golden Shell Collector, Minted Corsair and confirmed sale proceeds. The planner counts hand and board slots, protects sale targets and checks health costs. It avoids spending income solely for a refresh. It does not assume a further sale of a newly generated token, a future-turn payout, extra Battlecry triggers or the result of a random effect.

### P6 completion

The detailed turn tab totals income, gold spent, remaining gold and known health costs. Projected power funding is checked again after purchases, including available targets, reserved summon space and safe sales. Golden Shell Collector and Minted Corsair can leave an unneeded coin in hand. That card uses capacity and becomes spendable on the next confirmed hand update. The panel explains where uncertain effects or the search limit stop lookahead.

### P7 Solo combat simulator

1. **Creature effects.** The simulation resolves attacks, defensive keywords, cleave, Rally, Avenge, buffs on loss and summon, scaling stats, and selected start-of-combat effects. Printed stats and observed enchantments are separate. The approximation warning covers complex boards, incomplete information, and effects with variable magnitudes.
2. **Deathrattles and summons.** The audit checks the printed Deathrattles of the current normal and golden pool against the effect registry. The HUD splits starting bodies by combat effects, resources for later turns, and unrecognized triggers. It does not count every nested effect. Repeats, overflow, delayed summons, Reborn, resummoned Mechs, attached effects, and known hand minions share the combat state. Random minions use the catalogue with known lobby bans. Their distribution and historical bonuses are estimates.
3. **Powers and spells.** Practice uses active or confirmed effects, including Wingmen, Swatting Insects, Embrace Your Rage, Rapid Reanimation and Reborn Rites. Tavern spells include buffs, an immediate attack, an enemy Health change, delayed Beetles, repeated Deathrattles, and Unholy Ritual. During a live battle the first attack snapshot already contains opening changes. Do not run the start phase again. Earlier opponent snapshots retain visible combat attachments. Unknown enemy hand cards and undisclosed effects are not inferred.
4. **Comparison.** Practice compares the starting order to a finalist using 2,048 fresh trials per side. The HUD shows a move only above five percentage points of win gain and four points of win plus half-draw score, with an estimated lethal-risk increase under two percentage points when measurable. Locations refer to the original numbered cards and destinations are applied in sequence.
5. **Positioning.** One background job screens up to 5,039 alternative orders, protects key scaling units from moving ahead of their enablers, and resamples the leading candidates. A new board invalidates pending results. This is a sampled recommendation against a recent historical row. It cannot guarantee the optimal order against a hidden current opponent. No game inputs are sent.
6. **Validation.** Set HS_BG_TEST_NAMES to the matching catalogue and HS_BG_TEST_POWER_LOG to a Solo Power.log. Run `cargo test --release --offline --locked replay_estimates_battle_openings -- --ignored --nocapture`. Predictions are frozen at the first attack. A later hero attack identifies the winning side. For build 258741 a draw requires both rows empty at the end of minion combat (tag 3534 goes to zero), followed by a confirmed return to the tavern. Missing events alone never count as draws. The multiclass Brier score is the mean sum of squared errors across the three unrounded probabilities. Lower is better.

#### Ordinary Solo matches

**Settings → Advanced → Save anonymized combats on this PC** is on by default. It is independent of the forecast and overlay visibility. While the companion reads the active Power.log, confirmed Solo combats go to `%LOCALAPPDATA%\hs-bg-overlay\combats-v1\<build>\`. A background writer saves one JSON file per match and turn. File names use a locally salted match key so re-reading the log does not multiply records. The companion keeps the salt separately in `combat-salt`. Settings show how many new fights were saved in the current session and flag write failures. Disabling recording keeps existing files. There is no automatic deletion or upload.

Each record includes the opening used by the simulator, combat effects, minion attacks with targets and intermediate rows, the confirmed result, and final HUD outcome counts when available. Cards and entities have game-local references. The record excludes names, BattleTags, account IDs, opponent seat, raw seed, timestamps and source lines. Unusual boards can still be recognizable. Keep the archive private. Interruptions without a confirmed outcome, absent game seeds, missing openings and fights without an identified starting minion may leave gaps.

Use a matching `bg-names-<build>.json` for offline analysis. The test writes `recorded.jsonl` under the evaluation folder. Its `forecast` field contains the original completed simulation counts or null. The `outcomes` field holds the fresh simulation. Both use win, loss, draw order. Attack targets are used only for trace checks.

```powershell
$env:HS_BG_RECORD_DIR = Join-Path $env:LOCALAPPDATA 'hs-bg-overlay'
$env:HS_BG_TEST_NAMES = (Resolve-Path target/release/bg-names-258741.json).Path
$env:HS_BG_EVALUATION_DIR = 'target/ordinary'
cargo test --release --offline --locked evaluate_recorded_combats -- --ignored --nocapture
```

To backfill from existing Solo logs, set `HS_BG_TEST_POWER_LOG` as described below and run `cargo test --release --offline --locked archive_solo_combats -- --ignored --nocapture` first. Backfilled records keep the original forecast empty. The [public Firestone replay list](FIRESTONE_PUBLIC_REPLAYS.md) is kept separate from local validation.

The [local Solo evaluation](REPLAY_VALIDATION_SOLO.md) compares normal play with the Perfect Games archive. For build 258741 set `HS_BG_TEST_POWER_LOG` to the paths of the Solo logs separated by semicolons, `HS_BG_TEST_NAMES` to the matching card catalogue and `HS_BG_EVALUATION_DIR` to a dedicated output directory. Run `cargo test --release --offline --locked evaluate_solo_power_logs -- --ignored --nocapture`. The test replaces `solo.jsonl` in that directory with one row per confirmed fight. Outcomes are ordered win, loss, draw. Match numbers are local to the run. The test groups reconnects by nonzero game seed and turn, falling back to a separate game per CREATE_GAME when the seed is missing.

#### Live simulation timing

A background worker runs batches of 64 trials, preserving the random sequence and totals across batches. It reports the first estimate after 512 trials or at the first batch boundary after 16 ms, whichever comes first. It sends updates every 32 ms and the final result immediately. A fast fight can finish between frames. The first sample sets a soft time budget of 1.6 times the projected cost of 10,000 trials, bounded to 100–500 ms. The worker checks the budget between batches. A changed opening cancels the old job and discards its pending estimates.

Set `HS_BG_TEST_NAMES` to the matching catalogue file and `HS_BG_TEST_POWER_LOG` to one or more Solo Power.log paths separated by semicolons on Windows. Run `cargo test --release --offline --locked benchmark_live_combat -- --ignored --nocapture`. The benchmark checks outcomes, damage and lethal against a single seeded run of the same length.

A local release run with catalogue 258741 prepared 165 of 175 openings, including 77 full 7v7 boards. All 165 reached 10,000 trials. Direct simulation starts with a prepared fight. Worker timing includes thread startup, preparation and message delivery. Both exclude log parsing and rendering.

| Measurement | Median | P95 | Maximum |
| --- | ---: | ---: | ---: |
| Direct, 1,024 trials | 1.54 ms | 3.04 ms | 5.06 ms |
| Direct, 10,000 trials | 14.58 ms | 26.29 ms | 37.05 ms |
| Worker, first estimate | 1.37 ms | 2.21 ms | 2.82 ms |
| Worker, final estimate | 15.54 ms | 29.44 ms | 37.57 ms |

#### Comparing 10,000 and 100,000 trials

With the same log and catalogue variables, run `cargo test --release --offline --locked compare_combat_samples -- --ignored --nocapture`. Both runs use the same first 10,000 trials. The benchmark alternates their order and disables the live deadline. It measures direct simulation on prepared fights and scores only confirmed outcomes using the replay rules above.

On a Ryzen 5 7500F, all 165 prepared openings had confirmed outcomes (81 wins, 63 losses, 21 draws). Both sample sizes picked the same favorite in every fight. The mean absolute change in win probability was 0.081 percentage points, with a maximum of 1.057 points. Rounded percentages changed in 22 fights.

| Trials | Median | P95 | Maximum | Correct favorites | Mean Brier score |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 10,000 | 14.49 ms | 27.30 ms | 36.57 ms | 138/165 | 0.220448 |
| 100,000 | 143.60 ms | 275.02 ms | 363.41 ms | 138/165 | 0.220170 |

These offline timings exclude the game and rendering. The small score difference on this sample gives little reason to increase the live target.

#### Offline HSReplay import and divergence analysis

The developer tools support Firestone Solo HSReplay XML from build 258741, either plain XML or a ZIP with a root `replay.xml`. They use Python 3.11+, PowerShell, the offline Rust toolchain and `target/release/bg-names-258741.json`. To download an optional sample, set BG_REPLAY_ARCHIVE to a compatible HTTPS matches endpoint that provides a match list and replay ZIPs. The desktop app does not use this developer tool.

```powershell
.\tools\fetch_bg_replays.ps1 -Count 100
.\tools\analyze_bg_replays.ps1
```

To evaluate a separate sample from the same archive page, keep the original manifest and run the following commands.

```powershell
.\tools\fetch_bg_replays.ps1 -Count 100 -Holdout
.\tools\analyze_bg_replays.ps1 -Folder target/replays-258741-holdout
```

For a local folder of standalone replay files skip the download and run `.\tools\analyze_bg_replays.ps1 -Folder target/my-replays`. Use a dedicated folder. Each run writes `import.json`, `combats.jsonl`, `analysis.jsonl` and `report.html`. Before changing the engine, copy each sample's `analysis.jsonl` to `baseline.jsonl` in its own folder. The next run checks the match IDs, turns and actual outcomes and compares fights scored by both versions. Use `-ReuseImport` only when both the sample and importer are unchanged. The report is self-contained. Only following a replay link opens the external viewer. Raw archives can contain personal information. Keep them local.

The downloader verifies each SHA-256 digest from the configured archive. It caches the first 200 complete matches, then cycles through dominant tribes, prioritizing different heroes. The Firestone Perfect Games source is selected and heavily favors winners. Keep the manifest for repeatability. A complete archive entry can still have gaps in combat data.

The importer reads [HSReplay XML](https://github.com/HearthSim/hsreplay-xml) and maps [numeric tags](https://github.com/HearthSim/python-hearthstone/blob/master/hearthstone/enums.py) into the live opening parser. It drops account fields, resets the board at reconnects, and labels results from hero attacks or confirmed empty boards followed by a return to the tavern. The 10,000-trial forecast uses only the snapshot at the first minion attack, before its target is read. Lobby bans, hidden cards and some enchantments are unavailable. A separate diagnostic run follows recorded targets, trying up to 16 seeds for other random effects. It records the longest matching prefix, the next observed difference and recent triggers. Generated tokens are compared by slot and stats. A match checks the recorded attack checkpoints and winner, without proving every intermediate effect. A mismatch can also reflect random effects or incomplete data.

The live and offline engines now share the Automaton summon counter (+4/+2 per previous summon), eight known secrets, additional deathrattles and summons, Old God progress and positive Divine Shield tags. The importer masks opponent hand identities. Festergut's combinations and C'Thun's stat distribution are approximations. No opening in these samples had a global anomaly tag, so the anomaly rules have fixture coverage only.

| Sample | Paired fights | Correct favorites | Mean Brier ↓ | Actual outcome absent in 10,000 trials | Matching traces |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original 100 | 1,293 | 1,135 → 1,179 | 0.191491 → 0.130026 | 42 → 15 | 606 → 728 |
| Separate 100 | 1,283 | 1,131 → 1,184 | 0.184100 → 0.105649 | 44 → 8 | 611 → 696 |

The two manifests had no shared review IDs or archive hashes. Scored fights increased from 1,294 to 1,299 and from 1,284 to 1,285 respectively. Seven inconsistent shield openings and one previous simulation limit became scorable. One previously scored fight per sample reached the 256-step guard in the new version. The paired comparison excludes these changes in coverage. The report groups overlapping subsets by opening cards. These subsets measure the combined changes.

The [follow-up investigation of 23 zero-frequency results](REPLAY_ZERO_CASES.md) used both samples for development. It compared all 2,584 fights scored in the preceding run, including the newly scorable openings. The first sample went from 1,185 to 1,198 correct favorites, the second from 1,186 to 1,199. Mean Brier fell from 0.117527 to 0.094168. Recorded outcomes absent from all 10,000 trials fell from 23 to zero. Matching traces increased from 1,424 to 1,675. Of the 23 investigated fights, 19 matched at every checkpoint. Hidden hand summons remain estimates. The next independent evaluation needs fresh games.

The [independent 500-match evaluation](REPLAY_VALIDATION_500.md) scored 6,335 fights with the same engine. The favorite was correct in 5,855 fights (92.42%). In 33 fights the actual outcome never occurred in 10,000 trials. With another 200,000 trials per case, one of those outcomes occurred six times. The report documents all 33 cases and the limits of this selected sample.

The [paired rerun of all 700 matches](REPLAY_FIXES_700.md) reimported the original archives to recover set-aside copies and modular minion components. For a repeat comparison, keep the previous analysis as `baseline.jsonl`, then run `tools/analyze_bg_replays.ps1` for each sample without `-ReuseImport`. The default trace check still uses up to 16 alternative paths. Set `HS_BG_EXTENDED_TRACE=1` only for a separate diagnostic pass on difficult fights. This tries up to 4,096 paths without changing the forecast.

The [1,000-match evaluation and engine changes](REPLAY_VALIDATION_1000.md) separate the frozen forecast from the subsequent paired rerun on all 1,700 games. For a rare-outcome diagnostic, put just the selected fights in a separate `combats.jsonl`, point `HS_BG_REPLAYS` there, and set `HS_BG_REPLAY_REROLL=1` when running the ignored `analyze_bg_replays` test directly. It uses a different seed and 200,000 trials per fight, writing `reroll.jsonl` without overwriting the standard forecast. Clear the variable before the next standard run.

Run `python tools/test_bg_replays.py` to check import boundaries and `cargo test --release --locked --offline trace_checks` for the attack comparison fixture.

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

Settings groups controls by task. Use the section list on the left or the section menu in smaller windows. **General** controls guidance and practice across all profiles. **Appearance** previews size, opacity and docking with example data. **Shop** and **Discover** each have an **Adjust positions** diagram. **Positioning** shares its switch with the Position widget. **Advanced** contains OCR, guide translation, recordings and logs.

**Reset this section** asks for confirmation. It restores the shared options in that section and its options for the selected profile. Other profiles keep their layouts. Disabling a parent option preserves hidden choices.

Choose Основной, Компакт or Крупный in Settings or Ctrl+Shift+E → Виджеты. Each profile keeps its own panel position, font, opacity, scale, label calibration, widget visibility, anchors and widths. The main layout inherits previous settings. The strategy and detailed combat controls change display only. Number keys still require the foreground game and no modifier.

The order worker cancels superseded searches and uses fixed-size candidate records. The HUD polls less frequently while both windows are hidden. In five local release runs of the full-row replacement test the median dropped from 0.24 s to 0.12 s. This measures a cancelled job followed by a complete search. It does not measure game FPS.

Across five local logs the planner replay covered 3,220 shop states. Of those, 370 had a recent opponent row, 110 displayed a purchase comparison and 31 met the growth scenario requirements. Counts describe snapshots and can include several states from one turn. The existing combat replay still matched 144 of 170 outcomes.

### Solo play assistance

1. The optional portrait labels show tavern tier and the turn of the last encounter. A leading tribe needs at least two minions and a unique lead. Otherwise the label shows the card count. **Далее** uses NEXT_OPPONENT_PLAYER_ID. Only boards seen in the previous three turns can generate targeted shop or positioning suggestions. The ! is a rough warning when a snapshot no more than two turns old exceeds the current board's estimated strength by over 40%. Portrait labels are hidden on collisions.
2. Tab 1 shows the next step. Tab 3 and the desktop Match page show the projected sequence and remaining gold. Re-evaluation uses the current shop, known prices, hand capacity, copies and playable currency. Purchases remain in hand. Leveling, ordinary purchases, selected buff spells and known gold effects may lead to more steps. Sale proceeds use the logged value or a known price and are included in the purchase budget. A refresh, random effect, sale, hero power, triple or hand play ends the projection. The plan updates when game options change.
3. The optional counters use the latest local player and enchantment values for free rolls, next-turn extra gold, Tavern spell bonuses, Blood Gem bonuses, shop buffs, Undead Attack and supported Beast buffs. Active bonuses appear below the Match and Plan panels during recruitment. The bonus panel disappears when empty. There is no separate counter over the in-game coins. The game engine's MAXRESOURCES value is not interpreted as spendable gold.
4. The game provides the card browser. Local card data is still used for templates, lobby filters, rules and previews.
5. Drag the minion under the gold label to the gap marked in blue. The arrow shows one move at a time. Red chevrons flag neighbors currently exposed to cleave. If the labels would overlap another widget, a single instruction appears where space permits. On Match, hover the recommendation or the highlighted minion for details. On Plan (3), compare the gold and green portraits before and after the move. Hover a portrait to check the minion's stats and both positions. Moves are manual and advice updates with the next confirmed board. The position widget can be disabled independently. Rules consider cleave, shields, Taunt, Venomous, Reborn, build priorities and space for Deathrattle summons. In particular, Deflect-o-Bot should attack before Cord Puller's Microbot can restore its shield. Ambiguous boards and several adjacency-dependent effects suppress the advice. The opponent may have changed their board since the recorded turn.

### P1 decision assistance

- Hand advice distinguishes a legal play from a useful play. With a free slot, Flighty Scout stays in hand to summon a copy at combat start (double stats for golden). Free-Flying Feathermane stays in hand when a friendly Beast or All-type minion is present. The reminder yields to a different useful play, purchase or freeze.

- On tab 3, compare the current or pinned composition with a qualifying alternative. The panel counts distinct core cards on the board, shared pieces, displaced pieces and a currently affordable card. Hero-aware ordering breaks ties. A suggested pivot never changes a pin.
- Selling to replace a minion requires both a confirmed sell action and a replacement. The app protects pinned cards, tracked combat abilities, pairs in hand or on the board, golden cards, build pieces, persistent engines and cards without catalogue descriptions. Small minions with a one-time Battlecry are eligible through tier 4. Their text indicates the kind of effect, not the exact events that have fired.
- During a card choice, supported minions and known spells can receive a top pick and reason. The rules consider triples, missing core cards, synergy, pairs, Magnetic targets, stats, the hero and available minion data. Unknown effects and unrelated selection types can have no recommendation. Timewarp retains its separate Chronum plan.
- Discover tips appear below centered rows of two to four cards. The green pick matches the side panel. With hover details enabled, point at a card on the Match page to see its effect, build fit and related minions on the board or in hand. The panel flags a full board when you need space. Press **3** for the comparison in the original card order. If an option cannot be rated, the HUD withholds the green pick. Practice mode keeps the hints hidden until you press **3**. Toggle labels under **Настройки → Раскопка → Советы под картами раскопки**. The initial positions are estimates. During a choice, use Ctrl+Shift+E to adjust the center, height and spacing independently of the shop.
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

- During combat, the HUD uses both rows as observed at the first minion attack. It locks in the observed attacker and samples targets from that point. The estimate is cached until the inputs change. With client playback events in Power.log, the app keeps the first attack snapshot on screen through the combat animation, even when server options for the next shop are already available. The trainer records server events separately. During recruitment, the desktop Match page can show a separate practice fight against the next opponent's last recorded row, at most three turns old. With the combat forecast enabled, this practice view shows win, draw and loss percentages without a damage table. The opponent setting controls board previews and encounter history.
- Live forecasts use up to 10,000 trials. Practice estimates and hypothetical purchases use 1,024 trials with a fixed seed for consistent comparisons. The three percentages are simulated wins, draws and losses. Damage averages use the exact win or loss count before rounding. If a side never wins in the simulation, it deals zero damage. If a surviving minion’s tier is hidden, Rollbert calculates both limits using tiers 1 and 7, applies the damage cap to each trial and shows a range for average damage and lethal chance when the limits differ. Each lethal chance divides the victim's elimination count by all trials, including draws, and rounds to one decimal place. Unknown health or armor leaves lethal chance unavailable even when damage is known. A lethal requires damage to reach health plus armor after the logged damage cap. Incomplete or inconsistent rows suppress the estimate.
- The P7 section describes supported effects, background positioning search, evidence requirements and replay results. Hidden cards and unobserved actions remain uncertain even at rounded 0% and 100%.

### Window bounds and input

The egui HUD is permanently clipped to a compact rectangle (limited to 640 by 800 physical pixels and a fraction of the game client). Each card/action label is a separate small GDI-rendered layered popup with opaque content and color-keyed rounded corners, non-activating and click-through. No shop label can be larger than 360 by 100 pixels. The native test verifies the actual hidden Win32 marker rectangle, its input styles, and rejection of an oversized label. If native rendering fails, the application hides the labels, disables that optional setting and retains the compact HUD. Live game rendering still needs verification.
