# Super Mario 64, GBA Edition

![A screenshot showing Peach's Castle, the starting stage](doc/sm64-gba.png)

## Status

- [-] Rendering
    - [x] Implement basic rasterisation
    - [x] Texture support
- [-] Level geometry
    - [x] Build-time mesh processing
    - [x] Build-time flat colour derivation
    - [x] Support for stage switching
    - [-] Acceleration structure
    - [-] Render sky texture (DMA?)
- [-] Camera
    - [x] Vertex matrix transform
    - [x] Perspective transform
    - [x] Basic movement
- [-] Mario
    - [x] Basic rendering (blob)
    - [x] Basic camera-relative movement
    - [x] Gravity
    - [x] Basic collisions (push out of nearest surface)
    - [-] More complex movement
    - [-] Pre-render sprites for each limb
    - [-] Animations
- [-] Gameplay
    - [-] Scene changes
- [-] Debugging
    - [-] Build-time metrics switch
    - [-] Metric: pixel tests
    - [-] Metric: pixel draws
    - [-] Metric: vertex transforms
    - [-] Metric: polygon draws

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
