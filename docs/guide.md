# Termigate TD player guide

## Opening the game

Play the [browser version](https://sanekek.github.io/Termigate_TD/) or choose the download for your computer in the [README](../README.md#download-and-play). Open the extracted folder and keep its files together.

- **Mac** — Double-click **Play Termigate TD.command**. If macOS blocks it and you trust the download, open **System Settings → Privacy & Security**, find the message about the blocked file, and choose **Open Anyway**. Then open the launcher again.
- **Linux** — Double-click **termigate-td**. If your file manager cannot launch it, open a terminal in the extracted folder, type `./termigate-td`, and press **Enter**.

Use a terminal with true color support for the intended colors. If the game asks for more space, enlarge the window or reduce the terminal font size.

## Your first battle

The first visit to the courtyard opens a ten-shot gameplay tutorial. Use the arrows or click **Back** and **Next** to browse. On short terminals, **Tab** hides the instructions for a full view. Press **Tab** again or click anywhere to bring them back. Press **Esc** or click **Skip** to play immediately. Choose **Tutorial** from the courtyard or battle menu to see it again.

1. From the courtyard, press **M** to open the War Map. Select **The Green Road** and choose **Defend**.
2. You start with 200 gold and can build before the first wave. Click a tower card at the bottom of the screen, then click an open tile next to the road. An Archer Tower and a Barracks cost 175 gold together. Place them close enough that the archer can shoot enemies stopped by the defender.
3. Press **E** or click the wave bar when you're ready. Survive every wave with at least one gate life to win. In Campaign, you can call the next wave early for extra gold.
4. To inspect a built tower, right-click to clear your current selection, then click the tower. Its menu lets you upgrade or sell it. Ranged towers also let you choose which enemies to target.

## Towers

| Tower | What it does |
| --- | --- |
| Archer Tower | Shoots ground and flying enemies. A bend in the road can keep enemies in range longer. |
| Catapult | Damages groups of ground enemies with each shot. |
| Barracks | Sends a defender onto the road to hold enemies in place. A fallen defender returns after a delay. |
| Holy Chapel | Prioritizes flying enemies and ignores half of a target's armor. |

## Bestiary

Choose **Bestiary** from the battle or courtyard menu, or click its tab. During battle, **Tab** switches between the battlefield and the Bestiary. The Bestiary records each enemy kind after your first kill. Scroll with **Up/Down**, the mouse wheel, or by dragging the page with the left mouse button. Press **Esc** or right-click to return to the battlefield or courtyard.

## Campaign progress and Endless

Clear each campaign level for the first time to earn 30 peasants. Spend them on permanent upgrades at the four courtyard buildings. Each building offers tower upgrades and upgrades that benefit the kingdom. Gold is used for the current battle. Returning to the courtyard during a battle ends that run.

To play Endless, open the War Map and press **Tab** to switch modes, or click **Endless**. Once you start the first wave, new waves begin ten seconds after the last enemy from the previous wave appears, so waves can overlap. Cleared waves earn peasants when the run ends.

## Controls

**W/A/S/D** work anywhere the **Up/Left/Down/Right** arrows do, including with **Shift** to pan the camera.

| Action | Input |
| --- | --- |
| Open the War Map in the courtyard | **M** or click the gate |
| Move the battle cursor or focus a courtyard building | Arrow keys |
| Select a tower and build | **1**–**4**, then **Space** or **Enter** |
| Inspect a built tower | Press the selected tower's number again, move to the built tower, and press **Enter**. With the mouse, right-click to clear the selection, then click the tower. |
| Pan the camera | **Shift** + arrow keys, right-drag, or scroll |
| Start the first wave or call a campaign wave early | **E** or click the wave bar |
| Choose when campaign waves start | **Esc → Settings → Auto-wave** |
| Pause or resume | **p** |
| Switch between day and night | **n** |
| Open the menu or back out | **Esc** |
| Return to the courtyard from battle | **Esc**, then choose **Kingdom Hub** |
| Quit with confirmation | **Q**, then **↓** and **Enter** to quit or **Esc** to cancel |
| Quit immediately | **Ctrl+C** |

## Saves and settings

In Campaign, **Auto-wave On** starts each wave after the first as soon as the previous wave finishes spawning and awards the full early-start gold bonus. **Off** gives you a countdown after each wave finishes spawning. The next wave starts at zero, or you can press **E** or click the wave bar to start it early and earn gold for the remaining time.

Open **Settings** from the in-game menu to toggle unit HP text, change the frame-rate limit, or reset campaign progress. In the terminal edition, progress and settings are saved in `~/.local/share/termigate-td/progress.txt` by default. If `XDG_DATA_HOME` is set, the game uses that directory in place of `~/.local/share`. Set `TERMIGATE_TD_SAVE` to use a different file.

Open **Saves** from the game menu in the Kingdom Hub or in battle. **Download save** exports your campaign progress and preferences to a file you can move between the terminal and browser editions. In the terminal, enter a new file path or press **Enter** to use `termigate-td-progress.txt` in the working directory. The web edition uses your browser's downloads and stores progress in that site's localStorage. If your browser blocks storage, the game shows a warning and you can use **Download save** to keep a copy.

Choose **Import save** and enter the file path in the terminal or select the file in the browser. Confirm **Replace save** to apply it immediately and return to the Kingdom Hub. Importing replaces your current progress and settings and ends any active run.

## Rendering benchmark

Choose **Benchmark** from the battle or courtyard menu to measure how fast the game renders. **BattleBench** fills a battlefield with combat, while **SymbolWaveBench** covers the courtyard in animated glyphs and fireflies. Pick a workload, choose 20, 40, or 60 seconds, and select **Start Benchmark**.

The run ignores the normal frame-rate limit and then shows a report with average FPS, frame intervals, and per-phase results. Press **R** to repeat the same run, **D** to save the report (a `termigate-td-benchmark-…txt` file in the working directory, or a download in the browser), and **Esc** to return. Resizing the terminal restarts the run at the new size so all frames are measured at one grid. Browser runs are capped by the display refresh rate and terminal runs by the terminal's output speed, so compare reports made on the same platform with the same workload and grid.

## Build from source

With Rust and Cargo installed, run this from the repository root in a terminal.

```sh
cargo run --release
```

For iterative playtesting, `cargo run --profile play` uses a faster incremental profile; keep `--release` for validating the shipping build.

To build the downloadable archives, run **Package Termigate TD** from the repository's GitHub Actions tab. Each workflow artifact contains the archive for its platform.

### Edit a battlefield

Campaign maps and waves are plain text files included when the game builds. The first level shows the [map tile legend](../levels/level1.txt) and [wave format](../levels/level1.waves). Enemy groups can follow different routes from the same spawn point.

After editing a level, run it directly to try your changes. This command opens Broken Crossroads before its first wave.

```sh
cargo run --profile play -- --level 3
```
