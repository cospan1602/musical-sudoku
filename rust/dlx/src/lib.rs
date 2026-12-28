//! Knuth's Algorithm X with dancing links, for 4x4, 6x6 and 9x9 sudoku.
//!
//! Same exact cover model as js/solvers/dlx.js: a placement (cell, value) covers
//! four constraints (the cell, the value in its row, column and box), and a
//! solution covers every constraint exactly once. The node arrays are kept
//! between calls, because the generator asks this question hundreds of times
//! per puzzle.

use std::cell::RefCell;
use wasm_bindgen::prelude::*;

#[derive(Default)]
struct Dancer {
    l: Vec<u32>,
    r: Vec<u32>,
    u: Vec<u32>,
    d: Vec<u32>,
    c: Vec<u32>,
    row: Vec<u32>,
    s: Vec<u32>,
    next: usize,
    stack: Vec<u32>,
    first: Vec<u32>,
    count: u32,
}

impl Dancer {
    fn reset(&mut self, num_cols: usize, max_nodes: usize) {
        let size = num_cols + 1 + max_nodes;
        for v in [&mut self.l, &mut self.r, &mut self.u, &mut self.d, &mut self.c, &mut self.row] {
            v.clear();
            v.resize(size, 0);
        }
        self.s.clear();
        self.s.resize(num_cols + 1, 0);
        for c in 0..=num_cols {
            let c32 = c as u32;
            self.l[c] = if c == 0 { num_cols as u32 } else { c32 - 1 };
            self.r[c] = if c == num_cols { 0 } else { c32 + 1 };
            self.u[c] = c32;
            self.d[c] = c32;
            self.c[c] = c32;
        }
        self.next = num_cols + 1;
        self.stack.clear();
        self.first.clear();
        self.count = 0;
    }

    fn add_row(&mut self, row_id: u32, cols: [usize; 4]) {
        let first = self.next;
        for (k, col) in cols.into_iter().enumerate() {
            let c = col + 1;
            let x = self.next;
            self.next += 1;
            self.c[x] = c as u32;
            self.row[x] = row_id;
            // bottom of column c
            let up = self.u[c] as usize;
            self.u[x] = up as u32;
            self.d[x] = c as u32;
            self.d[up] = x as u32;
            self.u[c] = x as u32;
            self.s[c] += 1;
            // circular list of the row's nodes
            if k == 0 {
                self.l[x] = x as u32;
                self.r[x] = x as u32;
            } else {
                let last = self.l[first] as usize;
                self.l[x] = last as u32;
                self.r[x] = first as u32;
                self.r[last] = x as u32;
                self.l[first] = x as u32;
            }
        }
    }

    fn cover(&mut self, c: usize) {
        let (lc, rc) = (self.l[c], self.r[c]);
        self.r[lc as usize] = rc;
        self.l[rc as usize] = lc;
        let mut i = self.d[c] as usize;
        while i != c {
            let mut j = self.r[i] as usize;
            while j != i {
                let (uj, dj) = (self.u[j], self.d[j]);
                self.d[uj as usize] = dj;
                self.u[dj as usize] = uj;
                self.s[self.c[j] as usize] -= 1;
                j = self.r[j] as usize;
            }
            i = self.d[i] as usize;
        }
    }

    fn uncover(&mut self, c: usize) {
        let mut i = self.u[c] as usize;
        while i != c {
            let mut j = self.l[i] as usize;
            while j != i {
                self.s[self.c[j] as usize] += 1;
                let (uj, dj) = (self.u[j] as usize, self.d[j] as usize);
                self.d[uj] = j as u32;
                self.u[dj] = j as u32;
                j = self.l[j] as usize;
            }
            i = self.u[i] as usize;
        }
        self.r[self.l[c] as usize] = c as u32;
        self.l[self.r[c] as usize] = c as u32;
    }

    fn search(&mut self, limit: u32) {
        if self.r[0] == 0 {
            if self.count == 0 {
                self.first.clone_from(&self.stack);
            }
            self.count += 1;
            return;
        }
        // column with the fewest options left
        let mut c = self.r[0] as usize;
        let mut j = self.r[c] as usize;
        while j != 0 {
            if self.s[j] < self.s[c] {
                c = j;
            }
            j = self.r[j] as usize;
        }
        if self.s[c] == 0 {
            return;
        }
        self.cover(c);
        let mut r = self.d[c] as usize;
        while r != c && self.count < limit {
            self.stack.push(self.row[r]);
            let mut j = self.r[r] as usize;
            while j != r {
                self.cover(self.c[j] as usize);
                j = self.r[j] as usize;
            }
            self.search(limit);
            let mut j = self.l[r] as usize;
            while j != r {
                self.uncover(self.c[j] as usize);
                j = self.l[j] as usize;
            }
            self.stack.pop();
            r = self.d[r] as usize;
        }
        self.uncover(c);
    }
}

thread_local! {
    static DANCER: RefCell<Dancer> = RefCell::new(Dancer::default());
}

fn box_shape(n: usize) -> Option<(usize, usize)> {
    match n {
        4 => Some((2, 2)),
        6 => Some((2, 3)),
        9 => Some((3, 3)),
        _ => None,
    }
}

/// Counts solutions of `grid` (0 = empty) up to `limit`. If there is at least
/// one, the first is written into `solution` (same length as `grid`).
pub fn solve(n: usize, grid: &[u8], limit: u32, solution: Option<&mut [u8]>) -> u32 {
    let (br, bc) = box_shape(n).expect("grid size must be 4, 6 or 9");
    let total = n * n;
    assert_eq!(grid.len(), total, "grid must have n*n cells");
    DANCER.with_borrow_mut(|dancer| {
        dancer.reset(4 * total, total * n * 4);
        for i in 0..total {
            let (r, c) = (i / n, i % n);
            let b = (r / br) * (n / bc) + c / bc;
            for v in 1..=n {
                let given = grid[i] as usize;
                if given != 0 && given != v {
                    continue;
                }
                let d = v - 1;
                dancer.add_row((i * n + d) as u32, [i, total + r * n + d, 2 * total + c * n + d, 3 * total + b * n + d]);
            }
        }
        dancer.search(limit);
        if let Some(out) = solution {
            if dancer.count > 0 {
                out.fill(0);
                for &id in &dancer.first {
                    let id = id as usize;
                    out[id / n] = (id % n + 1) as u8;
                }
            }
        }
        dancer.count
    })
}

/// Number of solutions, stopping at `limit`.
#[wasm_bindgen]
pub fn count(n: usize, grid: &[u8], limit: u32) -> u32 {
    solve(n, grid, limit, None)
}

/// Writes the first solution into `out` and returns the count up to `limit`.
#[wasm_bindgen]
pub fn solve_into(n: usize, grid: &[u8], limit: u32, out: &mut [u8]) -> u32 {
    solve(n, grid, limit, Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Vec<u8> {
        s.bytes().map(|b| b - b'0').collect()
    }

    const CLASSIC: &str = "003020600900305001001806400008102900700000008006708200002609500800203009005010300";
    const CLASSIC_SOLUTION: &str = "483921657967345821251876493548132976729564138136798245372689514814253769695417382";
    const SEVENTEEN: &str = "000000010400000000020000000000050407008000300001090000300400200050100000000806000";

    #[test]
    fn solves_classic() {
        let mut out = vec![0; 81];
        assert_eq!(solve(9, &parse(CLASSIC), 2, Some(&mut out)), 1);
        assert_eq!(out, parse(CLASSIC_SOLUTION));
    }

    #[test]
    fn seventeen_clues_is_unique() {
        assert_eq!(count(9, &parse(SEVENTEEN), 2), 1);
    }

    #[test]
    fn empty_grids_hit_the_limit() {
        for n in [4, 6, 9] {
            assert_eq!(count(n, &vec![0; n * n], 5), 5);
        }
    }

    #[test]
    fn all_4x4_grids() {
        // there are exactly 288 4x4 sudoku grids
        assert_eq!(count(4, &[0; 16], 1000), 288);
    }

    #[test]
    fn contradiction_has_no_solution() {
        let mut g = parse(CLASSIC);
        g[0] = 6; // 6 is already in that row
        assert_eq!(count(9, &g, 2), 0);
    }

    #[test]
    fn state_does_not_leak_between_calls() {
        assert_eq!(count(9, &vec![0; 81], 2), 2);
        assert_eq!(count(4, &[0; 16], 1000), 288);
        assert_eq!(count(9, &parse(CLASSIC), 2), 1);
    }
}
