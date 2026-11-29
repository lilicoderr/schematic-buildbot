//! A planned craft as grid rows with the real item names that are carried.

use std::collections::BTreeMap;

/// The recipe's cells: each is empty or an index into the inputs.
pub fn cells(pattern: Option<&str>, inputs: &[(String, u32)], table: bool) -> Vec<Vec<Option<usize>>> {
    if let Some(p) = pattern {
        let cell = |c: char| c.to_digit(10).map(|d| d as usize).filter(|&d| d < inputs.len());
        return p.split('/').map(|row| row.chars().map(cell).collect()).collect();
    }
    let width = if table { 3 } else { 2 };
    let flat: Vec<usize> = inputs.iter().enumerate().flat_map(|(i, x)| std::iter::repeat_n(i, x.1 as usize)).collect();
    flat.chunks(width)
        .map(|row| (0..width).map(|k| row.get(k).copied()).collect())
        .collect()
}

/// Rows of real item names for as many crafts (up to `times`) as one filling of the grid can
/// take, with that number. `names(i)` lists what may serve as input `i`.
pub fn fill(
    shape: &[Vec<Option<usize>>],
    names: &dyn Fn(usize) -> Vec<String>,
    carried: &BTreeMap<String, u32>,
    times: u32,
) -> Option<(Vec<Vec<String>>, u32)> {
    (1..=times.min(64)).rev().find_map(|batch| {
        let mut left = carried.clone();
        let mut rows = Vec::new();
        for row in shape {
            let mut out = Vec::new();
            for cell in row {
                let Some(i) = cell else {
                    out.push(String::new());
                    continue;
                };
                // the most plentiful name that can still fill this slot `batch` times
                let have = |n: &String| left.get(n).copied().unwrap_or(0);
                let pick = names(*i).into_iter().rev().max_by_key(have).filter(|n| have(n) >= batch)?;
                *left.get_mut(&pick)? -= batch;
                out.push(pick);
            }
            rows.push(out);
        }
        Some((rows, batch))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickaxe_from_mixed_planks() {
        let inputs = [("oak_planks".to_string(), 3), ("stick".to_string(), 2)];
        let shape = cells(Some("000/.1./.1."), &inputs, true);
        let carried = BTreeMap::from([("oak_planks".into(), 1), ("birch_planks".into(), 2), ("stick".into(), 9)]);
        let names = |i: usize| match i {
            0 => vec!["oak_planks".to_string(), "birch_planks".to_string()],
            _ => vec!["stick".to_string()],
        };
        let (rows, batch) = fill(&shape, &names, &carried, 2).unwrap();
        assert_eq!(batch, 1);
        assert_eq!(rows[0].iter().filter(|n| *n == "birch_planks").count(), 2);
        assert_eq!(rows[1], ["", "stick", ""]);
    }

    #[test]
    fn shapeless_fills_rows() {
        let inputs = [("oak_log".to_string(), 1)];
        assert_eq!(cells(None, &inputs, false), vec![vec![Some(0), None]]);
    }
}
