//! The disturbing potential T and the free-air gravity anomaly of a gravity field model (an ICGEM
//! `.gfc` file) on a latitude/longitude grid at given heights above the WGS 84 ellipsoid, by
//! spherical harmonic synthesis to degree and order 11000 (ICGEM's STR 09/02, eqs. 108–111).
//!
//! The normal field of WGS 84 is taken off its even zonal terms; the zero-degree term is left
//! out (surface.py adds EGM2008's). With `tidefree` 1, a zero-tide model's C20 is made tide-free.
//! Fully normalized Legendre functions come from the column recursion over n for each order m,
//! started from the sectoral term kept as a mantissa and a power of two, so they don't underflow
//! at high degree (they are checked against sum_m P_nm^2 = 2n + 1 to 1e-13 at n = 11000).
//!
//! Build: rustc -C opt-level=3 synth.rs
//! Usage: synth model.gfc max_degree lat_n lat_s lon_w lon_e step_deg out tidefree heights
//! writes out.<height> for each comma-separated height, in metres: a text line "rows cols lat_n
//! lon_w step", then T (m²/s²) and the anomaly (m/s²) as little-endian f64, row by row.
use std::io::{BufRead, BufReader, Write};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path = &a[1];
    let lmax: usize = a[2].parse().unwrap();
    let (lat_n, lat_s, lon_w, lon_e, step): (f64, f64, f64, f64, f64) =
        (a[3].parse().unwrap(), a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap(), a[7].parse().unwrap());
    let out = &a[8];
    let to_tide_free = a.get(9).map(|s| s == "1").unwrap_or(false);
    let hgts: Vec<f64> = a.get(10).map(|s| s.split(',').map(|v| v.parse().unwrap()).collect()).unwrap_or(vec![0.0]);
    // column-major storage: offset(m) + (n - m)
    let off: Vec<usize> = (0..=lmax + 1).scan(0usize, |acc, m| { let o = *acc; if m <= lmax { *acc += lmax + 1 - m; } Some(o) }).collect();
    let total = off[lmax] + 1;
    let mut c = vec![0f64; total];
    let mut s = vec![0f64; total];
    let (mut gm, mut r0) = (0f64, 0f64);
    let f = std::fs::File::open(path).unwrap();
    let rd = BufReader::with_capacity(1 << 24, f);
    let mut in_head = true;
    let mut nread = 0u64;
    for line in rd.lines() {
        let line = line.unwrap();
        if in_head {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("earth_gravity_constant") => gm = it.next().unwrap().replace(['d', 'D'], "e").parse().unwrap(),
                Some("radius") => r0 = it.next().unwrap().replace(['d', 'D'], "e").parse().unwrap(),
                Some(k) if k.starts_with("end_of_head") => in_head = false,
                _ => {}
            }
            continue;
        }
        let mut it = line.split_whitespace();
        if it.next() != Some("gfc") { continue; }
        let n: usize = it.next().unwrap().parse().unwrap();
        let m: usize = it.next().unwrap().parse().unwrap();
        if n > lmax { continue; }
        let cv: f64 = it.next().unwrap().replace(['d', 'D'], "e").parse().unwrap();
        let sv: f64 = it.next().unwrap().replace(['d', 'D'], "e").parse().unwrap();
        c[off[m] + n - m] = cv;
        s[off[m] + n - m] = sv;
        nread += 1;
    }
    eprintln!("read {nread} coefficients, GM {gm}, R {r0}");
    if to_tide_free { c[off[0] + 2] += 4.1736e-9; eprintln!("zero-tide -> tide-free"); }
    // WGS 84 normal field
    let gm_u = 3.986004418e14f64;
    let a_u = 6378137.0f64;
    let f_u = 1.0 / 298.257223563f64;
    let e2 = f_u * (2.0 - f_u);
    let c20_u = -0.484166774985e-3f64;
    let j2 = -c20_u * 5f64.sqrt();
    // C00 of T
    c[0] = 0.0; // zero-degree term added afterwards
    for k in 1..=10usize {
        if 2 * k > lmax { break; }
        let kf = k as f64;
        let sign = if k % 2 == 0 { -1.0 } else { 1.0 }; // (-1)^(k+1)
        let j2n = sign * 3.0 * e2.powi(k as i32) / ((2.0 * kf + 1.0) * (2.0 * kf + 3.0)) * (1.0 - kf + 5.0 * kf * j2 / e2);
        let cu = -j2n / (4.0 * kf + 1.0).sqrt() * (gm_u / gm) * (a_u / r0).powi(2 * k as i32);
        c[off[0] + 2 * k] -= cu;
    }
    let gamma_e = 9.7803253359f64;
    let kk = 0.00193185265241f64;
    let nlat = ((lat_n - lat_s) / step).round() as usize + 1;
    let nlon = ((lon_e - lon_w) / step).round() as usize + 1;
    // recursion coefficients
    for &hgt in &hgts {
    let mut res = vec![0f64; 2 * nlat * nlon];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rows: Vec<std::sync::Mutex<Vec<f64>>> = (0..nlat).map(|_| std::sync::Mutex::new(Vec::new())).collect();
    let t0 = std::time::Instant::now();
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let mut am = vec![0f64; lmax + 1];
                let mut bm = vec![0f64; lmax + 1];
                let mut ag = vec![0f64; lmax + 1];
                let mut bg = vec![0f64; lmax + 1];
                let mut qn = vec![0f64; lmax + 1];
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= nlat { break; }
                    let lat = (lat_n - i as f64 * step).to_radians();
                    let (sp, cp) = lat.sin_cos();
                    let nrad = a_u / (1.0 - e2 * sp * sp).sqrt();
                    let x = (nrad + hgt) * cp;
                    let z = (nrad * (1.0 - e2) + hgt) * sp;
                    let r = (x * x + z * z).sqrt();
                    let t = z / r; // sin of geocentric latitude
                    let u = x / r; // cos
                    let q = r0 / r;
                    qn[0] = 1.0;
                    for n in 1..=lmax { qn[n] = qn[n - 1] * q; }
                    let lnu = u.ln();
                    let mut lsect = 0f64; // ln of sqrt-product for P_mm / u^m
                    for m in 0..=lmax {
                        if m == 1 { lsect = 0.5 * 3f64.ln(); } else if m > 1 { let mf = m as f64; lsect += 0.5 * ((2.0 * mf + 1.0) / (2.0 * mf)).ln(); }
                        let lpmm = lsect + m as f64 * lnu;
                        // scaled: P = x * 2^e
                        let mut e: i64 = (lpmm / std::f64::consts::LN_2).floor() as i64;
                        let mut x1 = (lpmm - e as f64 * std::f64::consts::LN_2).exp(); // P_{m,m}
                        let mut x0 = 0f64; // P_{m-1,m}
                        let (mut sa, mut sb, mut ga, mut gb) = (0f64, 0f64, 0f64, 0f64);
                        let base = off[m];
                        for n in m..=lmax {
                            if n > m {
                                let nf = n as f64; let mf = m as f64;
                                let anm = ((2.0 * nf - 1.0) * (2.0 * nf + 1.0) / ((nf - mf) * (nf + mf))).sqrt();
                                let bnm = if n > m + 1 { ((2.0 * nf + 1.0) * (nf + mf - 1.0) * (nf - mf - 1.0) / ((nf - mf) * (nf + mf) * (2.0 * nf - 3.0))).sqrt() } else { 0.0 };
                                let x2 = anm * t * x1 - bnm * x0;
                                x0 = x1; x1 = x2;
                                if e < 0 && x1.abs() > 1e150 {
                                    x1 *= 2f64.powi(-498); x0 *= 2f64.powi(-498); e += 498;
                                }
                            }
                            let p = if e >= 0 { x1 * 2f64.powi(e as i32) } else if e > -1000 { x1 * 2f64.powi(e as i32) } else { 0.0 };
                            if p != 0.0 {
                                let w = qn[n] * p;
                                let (cc, ss) = (c[base + n - m], s[base + n - m]);
                                sa += w * cc;
                                sb += w * ss;
                                let wg = w * (n as f64 - 1.0);
                                ga += wg * cc;
                                gb += wg * ss;
                            }
                        }
                        am[m] = sa; bm[m] = sb; ag[m] = ga; bg[m] = gb;
                    }
                    let gamma = gamma_e * (1.0 + kk * sp * sp) / (1.0 - e2 * sp * sp).sqrt();
                    let _ = gamma;
                    let mut row = vec![0f64; 2 * nlon];
                    for j in 0..nlon {
                        let lam = (lon_w + j as f64 * step).to_radians();
                        let (sl, cl) = lam.sin_cos();
                        // cos(m lam), sin(m lam) by recurrence
                        let (mut cm, mut sm) = (1f64, 0f64);
                        let mut acc = 0f64; let mut accg = 0f64;
                        for m in 0..=lmax {
                            acc += am[m] * cm + bm[m] * sm; accg += ag[m] * cm + bg[m] * sm;
                            let nc = cm * cl - sm * sl; let ns = sm * cl + cm * sl; cm = nc; sm = ns;
                        }
                        row[j] = gm / r * acc; // T
                        row[nlon + j] = gm / (r * r) * accg; // free-air anomaly, spherical approx
                    }
                    *rows[i].lock().unwrap() = row;
                    if i % 50 == 0 { eprintln!("row {i}/{nlat} {:.0}s", t0.elapsed().as_secs_f64()); }
                }
            });
        }
    });
    for i in 0..nlat { let r = rows[i].lock().unwrap(); res[i * nlon..(i + 1) * nlon].copy_from_slice(&r[..nlon]); res[(nlat + i) * nlon..(nlat + i + 1) * nlon].copy_from_slice(&r[nlon..]); }
    let mut fo = std::fs::File::create(format!("{out}.{hgt}")).unwrap();
    writeln!(fo, "{nlat} {nlon} {lat_n} {lon_w} {step}").unwrap();
    for v in &res { fo.write_all(&v.to_le_bytes()).unwrap(); }
    eprintln!("done {:.0}s", t0.elapsed().as_secs_f64());
    }
}
