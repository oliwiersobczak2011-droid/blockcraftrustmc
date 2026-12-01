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
It needs the `data` folder beside it (see Textures and Sounds).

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
- Updates replace `blockcraft.exe` and add missing textures and sounds. Saves,
  settings and your own files stay. After extracting new project files, close the
  launcher and start `Launcher.bat` from the project folder, so the new launcher
  is the one that runs.
- The previous exe is kept as `blockcraft.old.exe`. If a new build does not
  work, delete `blockcraft.exe` and rename the old one.
- To share the game, send people `blockcraft-windows.zip` from the **Releases**
  page. It contains a launcher that is already set up. It has the textures and
  sounds from `data` in the project folder, so copy yours there to include them.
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
      planks.png       sandstone.png    stone_bricks.png coal_ore.png
      crafting_table_top.png            crafting_table_side.png
      arm.png          sleeve.png
      porkchop.png     beef.png         stick.png        coal.png
      wooden_pickaxe.png  wooden_axe.png  wooden_shovel.png  wooden_sword.png
      stone_pickaxe.png   stone_axe.png   stone_shovel.png   stone_sword.png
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
- `arm.png` is the skin of your hand and `sleeve.png` the rest of the arm.
- Draw tools with the handle at the bottom left and the head at the top right.
  The same picture is used in the inventory and in your hand.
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

## Sounds

The sounds are in `dist\data\sounds`. Replace them with your own.

| File | Played when |
|---|---|
| `stone`, `dirt`, `grass`, `wood`, `sand`, `glass` | Breaking, placing or walking on such a block |
| `splash` | Jumping into water, or placing water |
| `hurt` | You get hurt |
| `eat` | Eating |
| `pickup` | Picking up an item |
| `tool_break` | A tool wears out |
| `pig`, `cow` | Now and then, from a nearby animal |
| `pig_hurt`, `cow_hurt` | Hitting an animal |
| `click` | Pressing a menu button |

- Each can be a `.wav` or an `.ogg` file. If both exist, the `.ogg` is used, so
  `pig.ogg` replaces the starter `pig.wav`.
- MP3 files do not work. Renaming one does not convert it.
- Keep them short. Sounds further away are quieter.
- Open the world again to hear changes.
- A missing or broken file is silent, and the info panel says why.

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
    sounds\          your sound files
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
| Start | Empty inventory | 64 of each block and item |
| Breaking | Hold the left button | One click |
| Health | 10 hearts | Cannot be hurt |
| Infinite blocks setting | Ignored | Works |
| R (return to start) | Off | On |

In survival:

- Falling more than 3 blocks hurts. Water breaks a fall.
- You can stay under water for 15 seconds. Then you lose a heart every second.
- Health does not come back by itself. Hold the right button with meat in your
  hand to eat it: one piece restores 2 hearts.
- Tools make breaking faster (see Tools). **Stone, sandstone, stone bricks and
  coal ore give nothing unless you break them with a pickaxe.**
- Grass gives dirt, and coal ore gives coal.
- When you die you can respawn at the start point. You keep your items.

## Animals

- Pigs and cows wander on land. Click them to hit, and they run away. It takes
  5 hits by hand, 3 with a wooden sword or 2 with a stone sword.
- A pig drops 1 to 3 raw porkchops, a cow 1 to 3 raw beef. Walk to the meat to
  pick it up.
- When few are left, new ones appear far from you.

## Water

- Water flows down and up to 7 blocks sideways. Two sources side by side fill
  the space between them. It does not flow into torches.
- Hold Space to swim up. Swim against a bank while holding Space to climb out.
- In creative, place water from the inventory. To remove a source, put a block
  in its place and break the block. There is no bucket in survival.

## Items and light

- A broken block drops as an item. Walk close to pick it up. Placing a block
  uses it up. A stack holds 64.
- **Q** drops one item from your hand, **Ctrl + Q** the whole stack.
- Items on the ground float in water, are saved with the world and disappear
  after 5 minutes. With a full inventory they stay on the ground.
- Torches and glowstone give light. A torch needs a block under it.
- With Shadows on, sunlight gets weaker under roofs, trees and in tunnels.

In the inventory (E):

| Action | Result |
|---|---|
| Left click | Pick up, put down, merge or swap a stack |
| Right click | Pick up half, or put down one |
| Shift + click | Move between the hotbar and the main inventory |
| 1 - 9 over a slot | Swap with that hotbar slot |
| Q over a slot | Drop one item (Ctrl + Q: the stack) |
| Click beside the window | Drop the carried stack (right click: one) |

The world keeps running while the inventory is open.

Older worlds still load. Their land does not change, so make a new world to get
coal. Worlds from before 0.8.0 open as creative worlds with animals added, and
get water in a free slot. Creative worlds from before 0.10.0 get a crafting
table in a free slot. The first save keeps a copy of the old file (`.old`,
`.v2.old`, `.v3.old` or `.v4.old`). Older versions of the game cannot open a
world saved by this one.

## Crafting

There are two crafting grids:

- **Inventory (E):** 2 x 2.
- **Crafting table:** 3 x 3. Place the table and **right click** it. Hold
  **left Shift** while right clicking to place a block against it.

The result appears right of the arrow. Click it to take it, or Shift + click to
craft as many as fit. Closing the screen puts the grid back; what does not fit
is dropped.

| You need | Shape | You get |
|---|---|---|
| 1 wood log | any slot | 4 planks |
| 4 planks | a 2 x 2 square | 1 crafting table |
| 2 planks | one above the other | 4 sticks |
| 1 coal, 1 stick | coal above the stick | 4 torches |
| 4 sand | a 2 x 2 square | 1 sandstone |
| 4 stone | a 2 x 2 square | 4 stone bricks |

Tools need the crafting table. `M` is planks (wooden tool) or stone (stone tool),
`S` is a stick, `.` is empty. A shape can also be mirrored.

```
Pickaxe    Axe     Shovel    Sword
 M M M     M M       M         M
 . S .     M S       S         M
 . S .     . S       S         S
```

Coal ore is in the stone underground, **only in worlds created with version 0.9.0
or newer**. New recipes go in `src/crafting.rs`.

## Tools

| Tool | Faster on |
|---|---|
| Pickaxe | Stone, sandstone, stone bricks, coal ore |
| Axe | Wood, planks, crafting table |
| Shovel | Grass, dirt, sand |
| Sword | Nothing, but hits animals hardest |

Seconds to break a block in survival:

| Block | Hand | Wooden tool | Stone tool |
|---|---|---|---|
| Dirt, sand | 0.8 | 0.4 | 0.2 |
| Wood, planks | 3.0 | 1.5 | 0.8 |
| Stone | 7.5 (no item) | 1.1 | 0.6 |
| Coal ore | 15 (no item) | 2.3 | 1.1 |

- A wooden tool lasts 59 uses, a stone tool 131. Breaking a block costs 1 use
  (2 with a sword), and hitting an animal 1 with a sword, 2 with other tools.
- A bar under the picture shows how worn a tool is. Tools do not stack.
- Creative mode has one of each tool and does not wear them out.

**Getting started in survival:** break wood, craft planks in the inventory, craft
a crafting table, then craft sticks. Place the table, make a wooden pickaxe, and
mine stone for better tools.

## Your hand

Your arm and the item you hold are shown on the right. It swings when you break,
hit or place, bobs when you walk and moves to your mouth when you eat.

## Chat and commands

- **T** opens the chat, **/** opens it ready for a command.
- **Enter** sends, **Esc** closes, **Up** and **Down** bring back earlier lines.
- The only command so far is `/help`. The chat accepts English letters, numbers
  and symbols. Messages are not saved.
- To add a command, write a function in `src/commands.rs` and list it in
  `COMMANDS`.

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
| Sound volume | 0% to 100% |

## Controls

| Key | Action |
|---|---|
| Esc | Pause, resume, or go back in menus |
| W A S D | Walk |
| Shift (left) | Sprint |
| Space | Jump, or swim up |
| Left button | Break a block (hold in survival), hit an animal |
| Right button | Place a block, use a crafting table, or hold to eat |
| Shift + right button | Place a block against a crafting table |
| 1 - 9, mouse wheel | Choose a hotbar slot |
| E | Open or close the inventory |
| Q (Ctrl + Q) | Drop one item (the stack) |
| T, / | Chat, command |
| R | Return to the start point (creative) |

The panel in the top left shows FPS, position, block, chunk, facing direction
and the selected block. Vsync is off, so FPS is not capped by the game
(screen tearing is possible; graphics driver settings can still limit FPS).

## Files

- `src/world.rs`: blocks, terrain, trees, physics, aiming (no Bevy)
- `src/game.rs`: breaking, placing, attacking, eating, throwing (no Bevy)
- `src/crafting.rs`, `src/drops.rs`: recipes and items on the ground (no Bevy)
- `src/chat.rs`, `src/commands.rs`: chat messages and commands (no Bevy)
- `src/sounds.rs`: the list of sounds (no Bevy)
- `src/tools.rs`: tool speed, damage and wear (no Bevy)
- `src/hand.rs`: how the hand is held and moves (no Bevy)
- `src/viewmodel.rs`: draws the hand
- `src/audio.rs`, `src/items.rs`, `src/chat_ui.rs`: play sounds, draw dropped
  items and the chat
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
