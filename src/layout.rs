//! Turns the matrix a keyboard reports into key positions, in key units.
use rk_protocol::Key;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Index into the list of keys the layout was made from.
    pub index: usize,
    pub code: u8,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub keys: Vec<Placed>,
    pub width: f32,
    pub height: f32,
}

const GAP: f32 = 0.25;
const MAIN: f32 = 15.0;

fn is_numpad(c: u8) -> bool {
    (83..=99).contains(&c)
}

pub fn build(keys: &[Key]) -> Layout {
    let has = |c: u8| keys.iter().any(|k| k.code == c);
    let numpad = has(95);
    // Navigation keys either form their own block (TKL) or one column at the edge.
    let block = !numpad && has(73) && has(71);
    let column = !block && keys.iter().any(|k| k.row > 0 && (74..=78).contains(&k.code));
    let compact = !block && has(82);
    let pad_x = if column { MAIN + 1.0 + GAP } else { MAIN };
    let first_row = keys.iter().map(|k| k.row).min().unwrap_or(0);
    let row_y = |row: u8| {
        let gap = if first_row == 0 && row > 0 && !compact { GAP } else { 0.0 };
        (row - first_row) as f32 + gap
    };
    let mut out: Vec<Placed> = Vec::with_capacity(keys.len());
    for row in first_row..6 {
        let y = row_y(row);
        let mut line: Vec<(usize, &Key)> = keys.iter().enumerate().filter(|(_, k)| k.row == row).collect();
        line.sort_by_key(|(_, k)| k.col);
        let mut put = |i: usize, k: &Key, x: f32, w: f32, h: f32| {
            out.push(Placed { index: i, code: k.code, x, y, w, h });
        };
        if row == 0 {
            let singles = line.len() >= 15 && compact && !(numpad && column);
            let mut extra = if block { MAIN + GAP } else { pad_x };
            for (n, (i, k)) in line.iter().enumerate() {
                let x = match k.code {
                    _ if singles => n as f32,
                    41 => 0.0,
                    c @ 58..=69 => {
                        let f = (c - 58) as f32;
                        let (start, gap) = if block { (2.0, 0.5) } else { (1.25, GAP) };
                        start + f + gap * (f / 4.0).floor()
                    }
                    76 if !numpad && !block => MAIN - 1.0,
                    _ => {
                        extra += 1.0;
                        extra - 1.0
                    }
                };
                put(*i, k, x, 1.0, 1.0);
            }
            continue;
        }

        let edge_key = |k: &Key| (70..=78).contains(&k.code);
        let arrow = |k: &Key| (79..=82).contains(&k.code);
        let mut nav = MAIN + if block { GAP } else { 0.0 };
        for (i, k) in &line {
            let x = match k.code {
                c if is_numpad(c) => {
                    let col = match c {
                        83 | 95 | 92 | 89 | 98 => 0.0,
                        84 | 96 | 93 | 90 => 1.0,
                        85 | 97 | 94 | 91 | 99 => 2.0,
                        _ => 3.0,
                    };
                    // Without the edge column the right arrow sits under the 1.
                    let single_zero = !column && c == 98;
                    let w = if c == 98 && column { 2.0 } else { 1.0 };
                    let h = if matches!(c, 87 | 88) { 2.0 } else { 1.0 };
                    put(*i, k, pad_x + col + single_zero as u8 as f32, w, h);
                    continue;
                }
                80 | 81 | 79 | 82 if block => MAIN + GAP + [2.0, 0.0, 1.0, 1.0][k.code as usize - 79],
                80 | 81 | 79 | 82 => [15.0, 13.0, 14.0, 14.0][k.code as usize - 79],
                _ if edge_key(k) => {
                    nav += 1.0;
                    nav - 1.0
                }
                _ => continue,
            };
            put(*i, k, x, 1.0, 1.0);
        }

        let main: Vec<_> = line.iter().filter(|(_, k)| !is_numpad(k.code) && !edge_key(k) && !arrow(k)).collect();
        let edge = match row {
            4 if compact => MAIN - 1.0,
            5 if compact => MAIN - 2.0,
            _ => MAIN,
        };
        let width = |k: &Key, n: usize| match (row, k.code) {
            (2, 43) => 1.5,
            (3, 57) => 1.75,
            // The extra key beside the left shift of ISO boards.
            (4, 225) if main.len() > 12 => 1.25,
            (4, 225) => 2.25,
            (5, _) if n < 3 => 1.25,
            (5, _) if !compact && main.len() <= 8 => 1.25,
            _ => 1.0,
        };
        // One key per row takes up whatever is left: the space bar, or the last key.
        let stretch = main.iter().position(|(_, k)| row == 5 && k.code == 44).unwrap_or(main.len().saturating_sub(1));
        let fixed: f32 = main.iter().enumerate().filter(|(n, _)| *n != stretch).map(|(n, (_, k))| width(k, n)).sum();
        let mut x = 0.0;
        for (n, (i, k)) in main.iter().enumerate() {
            let w = if n == stretch { (edge - fixed).max(1.0) } else { width(k, n) };
            put(*i, k, x, w, 1.0);
            x += w;
        }
    }
    let max = |f: fn(&Placed) -> f32| out.iter().map(f).fold(0.0, f32::max);
    Layout { width: max(|p| p.x + p.w), height: row_y(5) + 1.0, keys: out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn models() -> BTreeMap<u16, Vec<Key>> {
        let m: BTreeMap<u16, Vec<Vec<u8>>> = serde_json::from_str(include_str!("../tests/data/matrices.json")).unwrap();
        m.into_iter()
            .map(|(pid, rows)| {
                let keys = rows
                    .iter()
                    .enumerate()
                    .flat_map(|(r, row)| {
                        row.iter()
                            .enumerate()
                            .filter(|(_, c)| **c != 0)
                            .map(move |(c, code)| Key::new(*code, r as u8, c as u8))
                    })
                    .collect();
                (pid, keys)
            })
            .collect()
    }

    #[test]
    fn no_model_has_overlapping_or_stray_keys() {
        let models = models();
        assert_eq!(models.len(), rk_protocol::models::MODELS.len());
        for (pid, keys) in models {
            let l = build(&keys);
            assert_eq!(l.keys.len(), keys.len(), "{pid}");
            for (i, a) in l.keys.iter().enumerate() {
                assert!(a.x >= 0.0 && a.w >= 1.0 && a.x + a.w <= l.width + 0.01, "{pid} {a:?}");
                for b in &l.keys[i + 1..] {
                    let apart = a.x + a.w <= b.x + 0.01
                        || b.x + b.w <= a.x + 0.01
                        || a.y + a.h <= b.y + 0.01
                        || b.y + b.h <= a.y + 0.01;
                    assert!(apart, "{pid}: {a:?} overlaps {b:?}");
                }
            }
        }
    }

    #[test]
    fn c84_matches_the_real_board() {
        let keys = &models()[&5638];
        let l = build(keys);
        let at = |c: u8| {
            let p = l.keys.iter().find(|p| p.code == c).unwrap();
            (p.x, p.y, p.w)
        };
        assert_eq!((l.width, l.height), (16.0, 6.0));
        assert_eq!(at(41), (0.0, 0.0, 1.0));
        assert_eq!(at(76), (15.0, 0.0, 1.0));
        assert_eq!(at(42), (13.0, 1.0, 2.0));
        assert_eq!(at(40), (12.75, 3.0, 2.25));
        assert_eq!(at(229), (12.25, 4.0, 1.75));
        assert_eq!(at(82), (14.0, 4.0, 1.0));
        assert_eq!(at(44), (3.75, 5.0, 6.25));
        assert_eq!(at(81), (14.0, 5.0, 1.0));
    }
}
