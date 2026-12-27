# ![Termigate TD](docs/TERMIGATE_TD.png)

**A pixel-art tower defense game that runs in your terminal.**

Build towers, hold the gate, and upgrade your defenses between battles. Play through six campaign levels or see how long you can last on five Endless maps, using a mouse or keyboard.

Its benchmark also helped [speed up the Ladybird browser](#used-to-speed-up-ladybird).

[Play in your browser](https://sanekek.github.io/Termigate_TD/) · [Download and play](#download-and-play) · [Gameplay video](#gameplay-video) · [Screenshots](#screenshots) · [Player guide](docs/guide.md)

## Download and play

Play the [browser version](https://sanekek.github.io/Termigate_TD/) without installing anything.

[**Open the downloads page**](https://github.com/Sanekek/Termigate_TD/releases) to find prebuilt versions. When a release is available, open its **Assets** list, download the file for your computer, and extract it.

| Computer | Download | Open |
| --- | --- | --- |
| Mac with macOS 11 or later (Intel or Apple silicon) | [`Termigate-TD-macOS.zip`](https://github.com/Sanekek/Termigate_TD/releases) | **Play Termigate TD.command** |
| 64-bit Linux PC (Intel or AMD) | [`Termigate-TD-linux-x86_64.tar.gz`](https://github.com/Sanekek/Termigate_TD/releases) | **termigate-td** |
| ARM64 Linux | [`Termigate-TD-linux-arm64.tar.gz`](https://github.com/Sanekek/Termigate_TD/releases) | **termigate-td** |

The browser edition runs entirely on your device and saves progress in localStorage. To preview the downloadable web archive locally, see the [release guide](RELEASE.md#make-and-review-a-draft).

You can also [build the game from source](docs/guide.md#build-from-source).

Press **Q** to open the quit confirmation or **Ctrl+C** to exit immediately. The game saves campaign progress and settings automatically.

Read the [player guide](docs/guide.md) for help opening the game, a walkthrough of your first battle, and a controls reference.

## Gameplay video

[Watch the Termigate TD gameplay video](https://cdn.jsdelivr.net/gh/Sanekek/Termigate_TD@8c3523f847c77d20aaa4432ef9bf43cf7e0115e7/docs/termigate-td-gameplay.mp4)

## Screenshots

![Broken Crossroads, final wave](docs/screenshots/broken-crossroads.png)

![Pine Pass in Endless mode](docs/screenshots/pine-pass.png)

![Archery Range upgrade tree](docs/screenshots/archery-range.png)

![Barrow Road at night](docs/screenshots/barrow-road.png)

![Bestiary](docs/screenshots/bestiary.png)

## Used to speed up Ladybird

Termigate TD's built-in benchmark helped make canvas text rendering faster in the [Ladybird](https://ladybird.org) browser. Andreas Kling ran SymbolWaveBench and found that setting canvas fonts took up 83% of the main thread. He then fixed it in [LadybirdBrowser/ladybird#17615](https://github.com/LadybirdBrowser/ladybird/pull/17615).

| SymbolWaveBench in Ladybird | Before | After | Speedup |
| --- | --- | --- | --- |
| Andreas Kling (120 Hz display) | 22 FPS | 116 FPS | 5.3× |
| My laptop | 7.8 FPS | 50.5 FPS | 6.5× |

[Run the benchmark in your browser](https://sanekek.github.io/Termigate_TD/?mode=benchmark) or read [how it works](docs/guide.md#rendering-benchmark).

## License

Termigate TD is released under the [MIT License](LICENSE).
