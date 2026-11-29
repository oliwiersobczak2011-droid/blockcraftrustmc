# Blockcraft

A small Minecraft-style starter game in Rust, using the Bevy engine (0.18).

## Run it

1. Install Rust from https://rustup.rs (if you already have it: `rustup update`).
   On Windows, also install the C++ build tools if the installer asks.
   On Linux (Ubuntu/Debian):
   `sudo apt install g++ pkg-config libx11-dev libasound2-dev libudev-dev libxkbcommon-x11-0`
2. Open a terminal in this folder.
3. Run `cargo run --release`

The first build downloads and compiles Bevy, which takes several minutes.
Later builds are much faster.

To update the game without building on your PC, see "Launcher and updates
without building" below.

## Make the .exe (Windows)

Double-click `build.bat`. The finished game is `dist\blockcraft.exe`.
It needs the `data` folder beside it (see Textures).

## Launcher and updates without building

`Launcher.bat` opens a small window with **Play** and **Update** buttons. GitHub
builds the game on its own computers, and the launcher downloads the result.

### Set up once

1. Make a free account at https://github.com and install GitHub Desktop from
   https://desktop.github.com.
2. In GitHub Desktop: **File > Add local repository**, choose this folder, and
   accept the offer to create a repository here. Commit anything listed under
   **Changes**.
3. Press **Publish repository** and untick **Keep this code private**. The
   launcher can only download from a public repository, so anyone can see the
   code. `dist` (with your worlds and textures) is not uploaded.
4. On the repository's web page, open **Actions** and wait for the green tick.
   The first build is the slowest.
5. Double-click `Launcher.bat` in this folder. It finds the repository by itself
   (if not, type `yourname/repositoryname` and press **Save**). Press
   **Install** or **Update**, then **Play**.

### Each update

1. Extract the new files over this folder.
2. In GitHub Desktop, type a short summary, press **Commit**, then
   **Push origin**.
3. Wait for the green tick, then press **Update** in the launcher.

You do not need `build.bat`, Rust or the Visual Studio tools for this.

- The launcher uses the `dist` folder when it is in the project folder, and its
  own folder anywhere else.
- Updates replace `blockcraft.exe` and add missing textures. Saves, settings and
  your textures stay.
- The previous exe is kept as `blockcraft.old.exe`. If a new build does not
  work, delete `blockcraft.exe` and rename the old one.
- To share the game, send people `blockcraft-windows.zip` from the **Releases**
  page. It contains a launcher that is already set up. It has the textures from
  `data\textures` in the project folder, so copy yours there to include them.
- A red cross on the **Actions** page means the build failed. Open it and copy
  the first error.
- GitHub says standard build machines are free for public repositories:
  https://docs.github.com/en/billing/concepts/product-billing/github-actions

## Textures

After building, the game folder looks like this:

```
dist\
  blockcraft.exe
  data\
    textures\
      grass_top.png    grass_side.png   dirt.png     stone.png
      wood_top.png     wood_side.png    leaves.png   sand.png
      torch.png        glowstone.png    water.png
      pig.png          pig_face.png     cow.png          cow_face.png
      porkchop.png     beef.png
      heart.png        heart_empty.png  bubble.png
```

**Edit the files in `dist\data\textures`.** To share the game, send the whole
`dist` folder (the exe and `data` together).

- PNG only, any size from 4x4 to 128x128. Each file can have its own size.
  Square sizes 4, 8, 16, 32, 64 or 128 look best; others give uneven pixels.
- Keep the file names.
- Pixels more than half transparent become holes (see `leaves.png`). Water is
  drawn partly see-through by the game; other blocks cannot be.
- `pig.png` and `cow.png` cover the whole animal. `pig_face.png` and
  `cow_face.png` are the front of the head.
- The half heart is made from the left half of `heart.png` and the right half of
  `heart_empty.png`.
- `grass_side.png` is drawn upright. `dirt.png` is also the underside of grass.
- `torch.png`: draw the torch in the two middle sixteenths of the width, filling
  the bottom ten sixteenths (columns 8-9, rows 7-16 in a 16x16 file), on a
  transparent background.
- To see changes, go to the main menu and open the world again.
- A missing or wrong file shows pink and black squares, and the info panel says why.

`build.bat` copies only missing textures, so it never replaces your edits.
(`data\textures` in the project folder holds the starter versions.)

## Menus and worlds

- **Main menu:** Play, Settings or Quit.
- **Select world:** click a world to play it, or create a new one. Delete asks
  for a second click.
- **New world:** name and seed are optional. The same seed and choices give the
  same world. Click a choice to change it:

| Choice | Values |
|---|---|
| Mode | Survival, Creative |
| Terrain | Normal, Mountains, Flat |
| Surface | Natural (grass, with sand in low places), Grass, Sand, Stone |
| Trees | None, Few, Normal, Many |
| Water | On: seas and lakes, or ponds in a flat world. Off: none |
| Ground height | 1 to 30, flat worlds only |

For a flat world with trees, set Terrain to Flat and choose how many trees.

- **Pause menu:** press Esc. The game also pauses when you switch windows.

Worlds are saved when you pause, every 60 seconds, and when you close the game.

## Your files

```
dist\
  blockcraft.exe
  data\
    textures\        your PNG files
    saves\           one .bcw file per world
    settings.txt
```

- **Take a world out:** copy its `.bcw` file from `data\saves`.
- **Add a world:** put a `.bcw` file into `data\saves`, then open the world list.
- The first start copies worlds from the old place
  (`%APPDATA%\Blockcraft\saves`) into `data\saves`. The old files stay there.
- Rebuilding does not touch your saves or settings.
- Before sharing the `dist` folder, remove any worlds you want to keep private.

## Survival and creative

| | Survival | Creative |
|---|---|---|
| Start | Empty inventory | 64 of each block, including water |
| Breaking | Hold the left button | One click |
| Health | 10 hearts | Cannot be hurt |
| Infinite blocks setting | Ignored | Works |
| R (return to start) | Off | On |

In survival:

- Falling more than 3 blocks hurts. Water breaks a fall.
- You can stay under water for 15 seconds. Then you lose a heart every second.
- Health does not come back by itself. Hold the right button with meat in your
  hand to eat it: one piece restores 2 hearts.
- Breaking times: leaves are quick, wood takes 2 seconds, stone 3. There are no
  tools or crafting yet. Grass gives dirt.
- When you die you can respawn at the start point. You keep your items.

## Animals

- Pigs and cows wander on land. Click them to hit; 5 hits kill one, and it runs
  away when hit.
- A pig gives 1 to 3 raw porkchops, a cow 1 to 3 raw beef. The meat goes
  straight into your inventory.
- When few are left, new ones appear far from you.

## Water

- Water flows down and up to 7 blocks sideways. Two sources side by side fill
  the space between them. It does not flow into torches.
- Hold Space to swim up. Swim against a bank while holding Space to climb out.
- In creative, place water from the inventory. To remove a source, put a block
  in its place and break the block. There is no bucket in survival.

## Items and light

- Breaking a block collects it. Placing one uses it up. A stack holds 64.
- Torches and glowstone give light. A torch needs a block under it.
- With Shadows on, sunlight gets weaker under roofs, trees and in tunnels.

In the inventory (E):

| Action | Result |
|---|---|
| Left click | Pick up, put down, merge or swap a stack |
| Right click | Pick up half, or put down one |
| Shift + click | Move between the hotbar and the main inventory |
| 1 - 9 over a slot | Swap with that hotbar slot |

Worlds from older versions open as creative worlds with animals added, and get
water in a free slot. Their land does not change, so make a new world to see
seas and lakes. The first save keeps a copy of the old file (`.old` or
`.v2.old`). Versions before 0.8.0 cannot open a world saved by this one.

## Settings

Open them from the main menu or the pause menu.

| Setting | Meaning |
|---|---|
| Shadows | On by default: dark corners and sides, shade under roofs and trees. Off: even light by day |
| Night | Dark sky and dim moonlight |
| Infinite blocks | Creative only: placing blocks does not use them up |
| VSync | Limits FPS to your screen's refresh rate and stops tearing |
| Fullscreen | Borderless fullscreen |
| Info panel | The text in the top left corner |
| Field of view | 50 to 110 degrees |
| Mouse speed | 10% to 300% |

## Controls

| Key | Action |
|---|---|
| Esc | Pause, resume, or go back in menus |
| W A S D | Walk |
| Shift (left) | Sprint |
| Space | Jump, or swim up |
| Left button | Break a block (hold in survival), hit an animal |
| Right button | Place a block, or hold to eat |
| 1 - 9, mouse wheel | Choose a hotbar slot |
| E | Open or close the inventory |
| R | Return to the start point (creative) |

The panel in the top left shows FPS, position, block, chunk, facing direction
and the selected block. Vsync is off, so FPS is not capped by the game
(screen tearing is possible; graphics driver settings can still limit FPS).

## Files

- `src/world.rs`: blocks, terrain, trees, physics, aiming (no Bevy)
- `src/game.rs`: breaking, placing, attacking, eating (no Bevy)
- `src/water.rs`, `src/survival.rs`, `src/mobs.rs`: flowing water, health, pigs
  and cows (no Bevy)
- `src/creatures.rs`: draws the animals
- `src/light.rs`, `src/mesh.rs`: lighting and block shapes (no Bevy)
- `src/inventory.rs`, `src/icons.rs`: item rules and item pictures (no Bevy)
- `src/hud.rs`: hotbar and inventory screen
- `src/atlas.rs`: combines the textures into one picture (no Bevy)
- `src/textures.rs`: loads the PNG files
- `src/settings.rs`: settings file (no Bevy)
- `src/save.rs`: save files and world management (no Bevy)
- `src/menu.rs`: main menu, world screens, pause menu
- `src/main.rs`: window, camera, input, drawing
- `Launcher.bat`, `launcher.ps1`: the launcher
- `.github/workflows/build.yml`: the build on GitHub

Run the logic tests with `cargo test`.
