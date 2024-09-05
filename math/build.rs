use std::fs;

fn generate_atan2_lut() -> [[i16; 64]; 64] {
    let mut lut = [[0; 64]; 64];

    for y in 0..64 {
        for x in 0..64 {
            let val = (x as f32 - 32.0).atan2(y as f32 - 32.0);
            lut[x][y] = (val * (1 << 12) as f32) as i16;
        }
    }

    lut
}

fn main() {
    // LUTs
    fs::write("lut_atan2.data", bytemuck::bytes_of(&generate_atan2_lut())).unwrap();
}
