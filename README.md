# Super Mario 64, GBA Edition

![A screenshot showing Peach's Castle, the starting stage](doc/sm64-gba.png)

## Status

- [-] Rendering
    - [x] Implement basic rasterisation
    - [x] Texture support
    - [-] Particles
    - [-] Water
- [x] Level geometry
    - [x] Build-time mesh processing
    - [x] Build-time flat colour derivation
    - [x] Acceleration structure
    - [x] Render sky texture
- [-] Camera
    - [x] Vertex matrix transform
    - [x] Perspective transform
    - [x] Basic movement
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
        - [-] Butt slide
        - [-] Punch
        - [-] Kick
        - [-] Side jump
        - [-] Ledge grab
    - [x] Pre-render sprites for each limb
    - [x] Animations
- [-] Physics
    - [x] Collision detection
    - [x] Basic collision resolution
    - [-] Ordered/iterative collision resolution
    - [-] Moving terrain-like objects
- [-] Entities
    - [x] Find a good way to store and manage enemies
- [-] Scenes
    - [x] Stage changes
    - [x] Doors for scene transitions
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
- [-] Menu
    - [x] Pause menu
    - [-] Main menu
- [-] Audio
    - [x] Basic sample-based audio
    - [x] Simple additive mixer
    - [x] Support for playing sound effects through channels
    - [-] Sequenced music
- [-] Debugging
    - [x] Build-time metrics switch
    - [x] Metric: pixel tests
    - [x] Metric: pixel draws
    - [x] Metric: vertex transforms
    - [x] Metric: polygon draws

## Asset preparation

*TODO*

## Build

Build the game:

```
cargo build --release
```

## Run (emulator)

Run the executable with mGBA:

```
cargo run --release
```

## Run (hardware)

Prepare the `.gba` file like so:

```
arm-none-eabi-objcopy -O binary target/thumbv4t-nintendo-agb/release/sm64-gba target/sm64-gba.gba
gbafix target/sm64-gba.gba
```

Side-load the `.gba` using your desired method, such as a flash cart.

## Debugging

Disassemble function:

``
cargo asm -p sm64-gba --bin sm64-gba --rust <function name>
```
