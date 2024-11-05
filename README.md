# ![An icon showing Mario's head](doc/icon.png) Super Mario 64, GBA Edition

![A screenshot showing Peach's Castle, the starting stage](doc/sm64-gba.png)

## Status

- [-] Rendering
    - [x] Implement basic rasterisation
    - [x] Texture support
    - [x] Figures
        - [x] Animation
    - [x] Stage
        - [-] Water
            - [x] Water level
            - [x] Switch palette when underwater
            - [-] Interaction with figures
    - [x] Translucent shadows
    - [-] Particles
- [x] Level geometry
    - [x] Build-time mesh processing
    - [x] Build-time flat colour derivation
    - [x] Acceleration structure
    - [x] Render sky texture
- [-] Camera
    - [x] Vertex matrix transform
    - [x] Perspective transform
    - [x] Basic movement
    - [-] Camera reorientation
    - [-] First person
- [-] Mario
    - [x] Basic rendering (blob)
    - [x] Basic camera-relative movement
    - [x] Gravity
    - [x] More complex movement
        - [x] Wall slide/jump
        - [x] Long jump
        - [x] Triple jump
        - [x] Ground pound
        - [x] Crouch
        - [x] Dive
        - [x] Belly slide
        - [x] Butt slide
        - [-] Punch
        - [-] Kick
        - [-] Side jump
        - [-] Ledge grab
        - [-] Swimming
    - [x] Pre-render sprites for each limb
    - [x] Animations
- [-] Physics
    - [x] Collision detection
    - [x] Basic collision resolution
    - [-] Ordered/iterative collision resolution
    - [-] Moving terrain-like objects
- [-] Entities
    - [x] Implement ECS
    - [-] Objects
        - [x] Doors
        - [x] Stars
        - [-] Coins
        - [-] Trees
    - [-] Enemies
        - [-] Goombas
    - [-] Characters
        - [-] Toads
        - [-] Koopa the Quick
- [-] Scenes
    - [x] Stage changes
    - [-] Scene transitions
        - [x] Doors allow transitions
        - [x] Allow toggling stage elements when going through transitions
        - [x] Porthole
        - [x] Bowser face
    - [-] Separate 'stage' and 'scene'
    - [-] Intro sequence
- [-] Progression
    - [x] Stars
    - [-] Saving game state
    - [-] Associate stars with save state
- [-] Gameplay
    - [x] Scene changes
    - [x] Health
    - [-] Lives
- [-] Menu/UI
    - [x] Pause menu
    - [-] Main menu
    - [-] Signs
- [-] Audio
    - [x] Basic sample-based audio
    - [x] Simple additive mixer
    - [x] Support for playing sound effects through channels
    - [x] Background music
    - [-] Sequenced music
- [-] Debugging
    - [x] Build-time metrics switch
    - [x] Metric: pixel tests
    - [x] Metric: pixel draws
    - [x] Metric: vertex transforms
    - [x] Metric: polygon draws

## Build & run (mGBA)

Requirements:

1) Install [`rustup`](http://rustup.rs/).

3) Install mGBA (on Ubuntu, the package is `mgba-qt`).

Run the executable with mGBA (mGBA can run ELF executables directly):

```
# Build and run the game executable
cargo --config arch/gba.toml run --release
```

## Build (hardware / other emulators)

Requirements:

1) Install [`rustup`](http://rustup.rs/).

2) Install the freestanding ARM version of GCC's `binutils` (on Ubuntu, the package is `binutils-arm-none-eabi`).

3) Install `gbafix` (there are several implementations. Since you have Rust installed, `cargo install gbafix` will do).

```
# Build the game executable
cargo --config arch/gba.toml build --release

# Copy the contents of the game executable's ELF into a ROM binary
arm-none-eabi-objcopy -O binary target/gba/release/sm64-gba target/sm64-gba.gba

# Fix-up the ROM header such that it is compatible with the GBA's BIOS
gbafix target/sm64-gba.gba
```

Side-load the `.gba` using your desired method, such as a flash cart.

## Debugging

Requirements:

1) Installed `cargo-asm`, by running `cargo install cargo-show-asm`.

When developing, it's often useful to disassemble a specific function to ensure that the compiler is generating good
assembly code.

```
# Disassemble the given function with inline Rust annotations, stripping data (LUTs, etc.)
cargo asm --config arch/gba.toml -p sm64-gba --bin sm64-gba --color --rust --simplify --this-workspace -- 145 | grep -v "asciz"

# Disassemble math code
cargo asm --target armv5te-unknown-linux-gnueabi --rust -p sm64-gba-math --lib

# Inspect symbols in address order
arm-none-eabi-nm -S -C target/gba/release/sm64-gba | sort
```

## Testing

```
# Run tests
cargo test -p sm64-gba-math
```

## Material attributes

Stage material attributes are applied with material names like `<name>:attr0,attr1,attr2`.

Attributes include:

- `slide`: causes the player to enter a sliding state when standing on the surface
- `slippery`: reduces friction when moving on the surface
- `unsolid`: Surface does not partake in collision detection
- `floor`: Surface always behaves like a floor, no matter how steep
- `monkeybars`: Surface can be traversed when a ceiling
- `animate_u=<f32>` and `animate_v=<f32>`: Surface texture coordinates scroll by the given amount over one second
- `double_sided`: causes surfaces to have a front and back side, useful for transparent objects like fences
- `billboard`: causes surfaces to turn into a billboard. Ensure that you *do
not* triangular the surface or you will end up with multiple billboards
- `node=<name>`: label the surface as the origin of a particular world node. Can
be used to create entities, specify the spawn point, and much more
- `face=<name>`: label the surface as having particular non-trivial properties
(TODO: rename to `surface` and squash all other attributes into this)
