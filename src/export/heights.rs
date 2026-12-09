//! Terrains as `.heights` grids (`MHT1`), little-endian:
//!
//! | Bytes | What |
//! | --- | --- |
//! | 4 | `MHT1` |
//! | 4 + 4 | `width`, `depth`: samples along X and Z (u32) |
//! | 5 × 4 | origin X, origin Z, spacing, lowest and highest height (f32, world meters) |
//! | 2 a sample | heights, row by row with X fastest, from lowest (0) to highest (65535) |
//! | 1 a sample | flags; bit 0 set: the cell whose lowest corner is this sample is open (a tunnel mouth); the last row and column are 0 |
//!
//! Files written before holes were marked have all flags 0, so they read the
//! same.

pub(super) fn encode_heights(
    width: u32,
    depth: u32,
    spacing: f32,
    heights: &[f32],
    holes: &[u32],
    t: &crate::Transform,
) -> Result<Vec<u8>, String> {
    if t.rotation.iter().any(|v| v.abs() > 1e-6)
        || t.scale[0] <= 0.
        || (t.scale[0] - t.scale[2]).abs() > 1e-6
    {
        return Err("terrain heights require no rotation and equal positive X/Z scale".into());
    }
    let world: Vec<f32> = heights
        .iter()
        .map(|h| h * t.scale[1] + t.translation[1])
        .collect();
    if world.iter().any(|v| !v.is_finite()) {
        return Err("terrain heights overflow".into());
    }
    let lo = world.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = world
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max)
        .max(lo + 1e-3);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"MHT1");
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&depth.to_le_bytes());
    for f in [
        t.translation[0],
        t.translation[2],
        spacing * t.scale[0],
        lo,
        hi,
    ] {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    for h in world {
        bytes.extend_from_slice(
            &(((h - lo) / (hi - lo) * 65535.).round().clamp(0., 65535.) as u16).to_le_bytes(),
        );
    }
    let flags = bytes.len();
    bytes.resize(bytes.len() + heights.len(), 0);
    // Holes count cells row by row; flags count samples.
    let cells = width.saturating_sub(1);
    for &hole in holes {
        let (x, z) = (hole % cells.max(1), hole / cells.max(1));
        if cells > 0 && z + 1 < depth {
            bytes[flags + (z * width + x) as usize] |= 1;
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn open_cells_are_flagged_at_their_lowest_corner() {
        // Three by three samples, two by two cells; open the cell at x 1, z 0.
        let bytes =
            super::encode_heights(3, 3, 1., &[0.; 9], &[1], &crate::Transform::default()).unwrap();
        let flags = &bytes[32 + 9 * 2..];
        assert_eq!(flags, &[0, 1, 0, 0, 0, 0, 0, 0, 0]);
        let whole =
            super::encode_heights(3, 3, 1., &[0.; 9], &[], &crate::Transform::default()).unwrap();
        assert_eq!(whole.len(), bytes.len());
        assert!(whole[32 + 9 * 2..].iter().all(|&f| f == 0));
    }
}
