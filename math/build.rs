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

fn generate_sqrt_lut() -> [i16; 4096] {
    let mut lut = [0; 4096];

    for i in 0..lut.len() {
        // Scaled by 256
        lut[i] = ((i as f32).sqrt() * 256.0) as i16;
    }

    lut
}

fn main() {
    // LUTs
    fs::write("lut_atan2.data", bytemuck::bytes_of(&generate_atan2_lut())).unwrap();
    fs::write("lut_sqrt.data", bytemuck::bytes_of(&generate_sqrt_lut())).unwrap();
}
