//! RGB to xterm-256 colour quantization for terminals without truecolor.

/// Nearest xterm-256 colour (6x6x6 cube or grey ramp) for an RGB triple.
pub fn xterm256(r: u8, g: u8, b: u8) -> u8 {
    let level = |v: u8| -> u8 {
        match v {
            0..=47 => 0,
            48..=114 => 1,
            v => (v - 35) / 40,
        }
    };
    let cube = |l: u8| -> i32 { [0, 95, 135, 175, 215, 255][l as usize] };
    let (lr, lg, lb) = (level(r), level(g), level(b));
    let cube_idx = 16 + 36 * lr + 6 * lg + lb;
    let dist = |a: (i32, i32, i32)| {
        let (dr, dg, db) = (a.0 - r as i32, a.1 - g as i32, a.2 - b as i32);
        dr * dr + dg * dg + db * db
    };
    let cube_d = dist((cube(lr), cube(lg), cube(lb)));
    let avg = (r as i32 + g as i32 + b as i32) / 3;
    let grey_step = ((avg - 8).max(0) / 10).min(23);
    let grey = 8 + grey_step * 10;
    if dist((grey, grey, grey)) < cube_d {
        232 + grey_step as u8
    } else {
        cube_idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantizes_to_the_nearest_xterm_colour() {
        assert_eq!(xterm256(255, 255, 255), 231);
        assert_eq!(xterm256(0, 0, 0), 16);
        assert_eq!(xterm256(255, 0, 0), 196);
        assert!((232..=255).contains(&xterm256(128, 128, 128)));
    }
}
