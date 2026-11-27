//! Modified median-cut quantisation (MMCQ), used to pick the "dominant" colour.
//!
//! This is a deliberate, line-for-line port of `@lokesh.dhakar/quantize` (MIT,
//! after Nick Rabinowitz's quantize.js, itself after Leptonica), because the
//! original encoder takes `palette[0]` from it and its quirks decide the
//! result. Quirks kept on purpose:
//!   * the initial box bounds use an `else if`, so the first pixel can fail to
//!     contribute to a box's upper bound (see `from_pixels`);
//!   * when there are no more unique colours than requested, the palette is
//!     simply those colours in first-seen order;
//!   * palette order is the pop order of a stable-sorted priority queue.

const SIGBITS: i32 = 5;
const RSHIFT: i32 = 8 - SIGBITS;
const MAX_ITERATIONS: u32 = 1000;
const FRACT_BY_POPULATIONS: f64 = 0.75;
const HISTO_SIZE: usize = 1 << (3 * SIGBITS);

type Histo = Vec<u32>;

fn index(r: i32, g: i32, b: i32) -> usize {
    ((r << (2 * SIGBITS)) + (g << SIGBITS) + b) as usize
}

/// A box in the 5-bit-per-channel colour cube: r1, r2, g1, g2, b1, b2.
#[derive(Clone, Copy)]
struct VBox {
    d: [i32; 6],
}

impl VBox {
    fn volume(&self) -> i64 {
        let d = &self.d;
        (d[1] - d[0] + 1) as i64 * (d[3] - d[2] + 1) as i64 * (d[5] - d[4] + 1) as i64
    }

    fn count(&self, h: &Histo) -> u64 {
        let d = &self.d;
        let mut n = 0u64;
        for i in d[0]..=d[1] {
            for j in d[2]..=d[3] {
                for k in d[4]..=d[5] {
                    n += h[index(i, j, k)] as u64;
                }
            }
        }
        n
    }

    fn avg(&self, h: &Histo) -> [i32; 3] {
        let d = &self.d;
        let mult = 1 << RSHIFT;
        if d[0] == d[1] && d[2] == d[3] && d[4] == d[5] {
            return [d[0] << RSHIFT, d[2] << RSHIFT, d[4] << RSHIFT];
        }
        let (mut ntot, mut rsum, mut gsum, mut bsum) = (0u64, 0f64, 0f64, 0f64);
        for i in d[0]..=d[1] {
            for j in d[2]..=d[3] {
                for k in d[4]..=d[5] {
                    let hv = h[index(i, j, k)] as u64;
                    ntot += hv;
                    rsum += hv as f64 * (i as f64 + 0.5) * mult as f64;
                    gsum += hv as f64 * (j as f64 + 0.5) * mult as f64;
                    bsum += hv as f64 * (k as f64 + 0.5) * mult as f64;
                }
            }
        }
        if ntot > 0 {
            let n = ntot as f64;
            // `~~x` in JS truncates toward zero, as does `as i32`.
            [(rsum / n) as i32, (gsum / n) as i32, (bsum / n) as i32]
        } else {
            let c = |lo: i32, hi: i32| (mult as f64 * (lo + hi + 1) as f64 / 2.0) as i32;
            [c(d[0], d[1]), c(d[2], d[3]), c(d[4], d[5])]
        }
    }
}

/// The original's stable-sorted, lazily-sorted priority queue.
struct Queue<'a> {
    items: Vec<VBox>,
    sorted: bool,
    by_volume: bool,
    histo: &'a Histo,
}

impl<'a> Queue<'a> {
    fn new(histo: &'a Histo, by_volume: bool) -> Self {
        Queue { items: Vec::new(), sorted: false, by_volume, histo }
    }
    fn key(&self, b: &VBox) -> i64 {
        let c = b.count(self.histo) as i64;
        if self.by_volume { c * b.volume() } else { c }
    }
    fn push(&mut self, b: VBox) {
        self.items.push(b);
        self.sorted = false;
    }
    fn pop(&mut self) -> Option<VBox> {
        if !self.sorted {
            let mut keyed: Vec<(i64, VBox)> = self.items.iter().map(|b| (self.key(b), *b)).collect();
            keyed.sort_by_key(|(k, _)| *k); // stable, like V8's sort
            self.items = keyed.into_iter().map(|(_, b)| b).collect();
            self.sorted = true;
        }
        self.items.pop()
    }
    fn len(&self) -> usize {
        self.items.len()
    }
}

fn from_pixels(pixels: &[[u8; 3]]) -> VBox {
    let (mut rmin, mut rmax) = (1_000_000, 0);
    let (mut gmin, mut gmax) = (1_000_000, 0);
    let (mut bmin, mut bmax) = (1_000_000, 0);
    for p in pixels {
        let (r, g, b) = ((p[0] as i32) >> RSHIFT, (p[1] as i32) >> RSHIFT, (p[2] as i32) >> RSHIFT);
        // Faithful to the original's `if (x < min) min = x; else if (x > max) max = x;`
        if r < rmin { rmin = r } else if r > rmax { rmax = r }
        if g < gmin { gmin = g } else if g > gmax { gmax = g }
        if b < bmin { bmin = b } else if b > bmax { bmax = b }
    }
    VBox { d: [rmin, rmax, gmin, gmax, bmin, bmax] }
}

fn at(a: &[i64; 33], i: i32) -> i64 {
    if (0..33).contains(&i) { a[i as usize] } else { 0 }
}

/// Returns None when the box is empty. The second box is None when the first
/// is just a copy (single-pixel box). Err mirrors a TypeError in the original.
fn median_cut(h: &Histo, vb: &VBox) -> Result<Option<(VBox, Option<VBox>)>, ()> {
    let n = vb.count(h);
    if n == 0 {
        return Ok(None);
    }
    if n == 1 {
        return Ok(Some((*vb, None)));
    }
    let d = vb.d;
    let (rw, gw, bw) = (d[1] - d[0] + 1, d[3] - d[2] + 1, d[5] - d[4] + 1);
    let maxw = rw.max(gw).max(bw);
    let axis = if maxw == rw { 0 } else if maxw == gw { 1 } else { 2 };
    let (lo, hi) = (d[2 * axis], d[2 * axis + 1]);

    let mut partial = [0i64; 33];
    let mut total = 0i64;
    for i in lo..=hi {
        let mut sum = 0i64;
        match axis {
            0 => for j in d[2]..=d[3] { for k in d[4]..=d[5] { sum += h[index(i, j, k)] as i64 } },
            1 => for j in d[0]..=d[1] { for k in d[4]..=d[5] { sum += h[index(j, i, k)] as i64 } },
            _ => for j in d[0]..=d[1] { for k in d[2]..=d[3] { sum += h[index(j, k, i)] as i64 } },
        }
        total += sum;
        partial[i as usize] = total;
    }
    let mut lookahead = [0i64; 33];
    for i in lo..=hi {
        lookahead[i as usize] = total - partial[i as usize];
    }

    for i in lo..=hi {
        if partial[i as usize] as f64 > total as f64 / 2.0 {
            let (left, right) = (i - lo, hi - i);
            let mut d2 = if left <= right {
                (hi - 1).min((i as f64 + right as f64 / 2.0) as i32)
            } else {
                lo.max((i as f64 - 1.0 - left as f64 / 2.0) as i32)
            };
            while at(&partial, d2) == 0 {
                d2 += 1;
            }
            let mut count2 = at(&lookahead, d2);
            while count2 == 0 && at(&partial, d2 - 1) != 0 {
                d2 -= 1;
                count2 = at(&lookahead, d2);
            }
            let (mut v1, mut v2) = (*vb, *vb);
            v1.d[2 * axis + 1] = d2;
            v2.d[2 * axis] = d2 + 1;
            return Ok(Some((v1, Some(v2))));
        }
    }
    Err(())
}

fn iterate(q: &mut Queue, target: f64, histo: &Histo) -> Result<(), ()> {
    let mut ncolors = q.len();
    let mut niters = 0u32;
    while niters < MAX_ITERATIONS {
        if ncolors as f64 >= target {
            return Ok(());
        }
        niters += 1;
        let Some(vb) = q.pop() else { return Ok(()) };
        if vb.count(histo) == 0 {
            q.push(vb); // just put it back
            niters += 1;
            continue;
        }
        match median_cut(histo, &vb)? {
            None => return Ok(()),
            Some((v1, v2)) => {
                q.push(v1);
                if let Some(v2) = v2 {
                    q.push(v2);
                    ncolors += 1;
                }
            }
        }
    }
    Ok(())
}

/// `palette[0]` of `quantize(pixels, max_colors)`, or None for no pixels.
/// Err mirrors the original throwing; callers should report it.
pub fn first_palette_color(pixels: &[[u8; 3]], max_colors: usize) -> Result<Option<[u8; 3]>, ()> {
    if pixels.is_empty() {
        return Ok(None);
    }
    // Unique colours, first-seen order. Few enough => that *is* the palette.
    let mut unique: Vec<[u8; 3]> = Vec::new();
    for p in pixels {
        if !unique.contains(p) {
            unique.push(*p);
            if unique.len() > max_colors {
                break;
            }
        }
    }
    if unique.len() <= max_colors {
        return Ok(Some(unique[0]));
    }

    let mut histo: Histo = vec![0; HISTO_SIZE];
    for p in pixels {
        histo[index((p[0] as i32) >> RSHIFT, (p[1] as i32) >> RSHIFT, (p[2] as i32) >> RSHIFT)] += 1;
    }
    let mut pq = Queue::new(&histo, false);
    pq.push(from_pixels(pixels));
    iterate(&mut pq, FRACT_BY_POPULATIONS * max_colors as f64, &histo)?;

    let mut pq2 = Queue::new(&histo, true);
    while let Some(b) = pq.pop() {
        pq2.push(b);
    }
    iterate(&mut pq2, max_colors as f64, &histo)?;

    Ok(pq2.pop().map(|b| {
        let a = b.avg(&histo);
        [a[0] as u8, a[1] as u8, a[2] as u8]
    }))
}
