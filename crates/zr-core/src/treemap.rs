//! Squarified treemap layout, the drawing behind the disk-usage window.
//!
//! Port of the algorithm used by WinRust's disk map: sort children by size,
//! fill the shortest row until adding one more tile would make it worse.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tile {
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Tile {
    pub fn area(&self) -> f32 {
        self.w * self.h
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

fn worst_ratio(row: &[f32], side: f32) -> f32 {
    if row.is_empty() || side <= 0.0 {
        return f32::INFINITY;
    }
    let sum: f32 = row.iter().sum();
    if sum <= 0.0 {
        return f32::INFINITY;
    }
    let max = row.iter().cloned().fold(f32::MIN, f32::max);
    let min = row.iter().cloned().fold(f32::MAX, f32::min);
    let side2 = side * side;
    let sum2 = sum * sum;
    (side2 * max / sum2).max(sum2 / (side2 * min))
}

/// Lay `values` out into a `width` x `height` rectangle. Areas are
/// proportional to the values, in the order given.
pub fn squarify(values: &[f64], width: f32, height: f32) -> Vec<Tile> {
    let mut tiles = Vec::with_capacity(values.len());
    let total: f64 = values.iter().filter(|v| **v > 0.0).sum();
    if total <= 0.0 || width <= 0.0 || height <= 0.0 {
        return tiles;
    }
    let scale = (width as f64 * height as f64) / total;
    let areas: Vec<f32> = values
        .iter()
        .map(|v| if *v > 0.0 { (v * scale) as f32 } else { 0.0 })
        .collect();

    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut w = width;
    let mut h = height;
    let mut i = 0;

    while i < areas.len() {
        let side = w.min(h);
        if side <= 0.0 {
            break;
        }
        let mut row: Vec<f32> = vec![areas[i]];
        let mut j = i + 1;
        while j < areas.len() {
            let mut candidate = row.clone();
            candidate.push(areas[j]);
            if worst_ratio(&candidate, side) <= worst_ratio(&row, side) {
                row = candidate;
                j += 1;
            } else {
                break;
            }
        }

        let row_sum: f32 = row.iter().sum();
        let horizontal = w >= h;
        let thickness = if side > 0.0 { row_sum / side } else { 0.0 };

        let mut offset = 0.0f32;
        for (k, area) in row.iter().enumerate() {
            let index = i + k;
            let length = if thickness > 0.0 {
                area / thickness
            } else {
                0.0
            };
            if horizontal {
                tiles.push(Tile {
                    index,
                    x,
                    y: y + offset,
                    w: thickness.min(w),
                    h: length.min(h - offset),
                });
            } else {
                tiles.push(Tile {
                    index,
                    x: x + offset,
                    y,
                    w: length.min(w - offset),
                    h: thickness.min(h),
                });
            }
            offset += length;
        }

        if horizontal {
            x += thickness;
            w -= thickness;
        } else {
            y += thickness;
            h -= thickness;
        }
        i = j;
        if w <= 0.001 || h <= 0.001 {
            break;
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total_area(tiles: &[Tile]) -> f32 {
        tiles.iter().map(|t| t.area()).sum()
    }

    #[test]
    fn one_tile_fills_the_rectangle() {
        let tiles = squarify(&[1.0], 100.0, 50.0);
        assert_eq!(tiles.len(), 1);
        assert!((tiles[0].area() - 5000.0).abs() < 0.5);
    }

    #[test]
    fn areas_are_proportional_to_values() {
        let tiles = squarify(&[3.0, 1.0], 100.0, 100.0);
        assert_eq!(tiles.len(), 2);
        let ratio = tiles[0].area() / tiles[1].area();
        assert!((ratio - 3.0).abs() < 0.01, "ratio was {ratio}");
    }

    #[test]
    fn tiles_stay_inside_the_rectangle_and_do_not_overlap() {
        let values = [40.0, 20.0, 15.0, 10.0, 8.0, 5.0, 2.0];
        let tiles = squarify(&values, 300.0, 200.0);
        assert_eq!(tiles.len(), values.len());
        for tile in &tiles {
            assert!(tile.x >= -0.01 && tile.y >= -0.01);
            assert!(tile.x + tile.w <= 300.01, "{tile:?}");
            assert!(tile.y + tile.h <= 200.01, "{tile:?}");
        }
        for (a, b) in tiles.iter().zip(tiles.iter().skip(1)) {
            let overlap_w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
            let overlap_h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
            let overlap = overlap_w.max(0.0) * overlap_h.max(0.0);
            assert!(overlap < 1.0, "tiles overlap: {a:?} {b:?}");
        }
        assert!((total_area(&tiles) - 60_000.0).abs() < 200.0);
    }

    #[test]
    fn indices_cover_every_input() {
        let tiles = squarify(&[5.0, 4.0, 3.0, 2.0, 1.0], 200.0, 100.0);
        let mut indices: Vec<usize> = tiles.iter().map(|t| t.index).collect();
        indices.sort();
        assert_eq!(indices, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn zero_and_empty_inputs_produce_no_tiles() {
        assert!(squarify(&[], 100.0, 100.0).is_empty());
        assert!(squarify(&[0.0, 0.0], 100.0, 100.0).is_empty());
        assert!(squarify(&[1.0], 0.0, 100.0).is_empty());
    }

    #[test]
    fn hit_testing_finds_the_tile_under_a_point() {
        let tiles = squarify(&[1.0], 100.0, 100.0);
        assert!(tiles[0].contains(50.0, 50.0));
        assert!(!tiles[0].contains(150.0, 50.0));
    }
}
