# Super Mario 64, GBA Edition

![A screenshot showing Peach's Castle, the starting stage](doc/sm64-gba.png)

## Status

- [-] Rendering
    - [x] Implement basic rasterisation
    - [x] Texture support
- [-] Level geometry
    - [x] Build-time mesh processing
    - [x] Build-time flat colour derivation
    - [-] Acceleration structure
    - [-] Render sky texture (DMA?)
- [-] Camera
    - [x] Vertex matrix transform
    - [x] Perspective transform
    - [x] Basic movement
- [-] Mario
    - [-] Basic rendering (blob)
    - [-] Basic camera-relative movement
    - [-] Gravity
    - [-] Basic collisions (push out of nearest surface)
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

## Build

```
cargo build --release
arm-none-eabi-objcopy -O binary target/thumbv4t-nintendo-agb/release/sm64-gba target/sm64-gba.gba
gbafix target/sm64-gba.gba
```
