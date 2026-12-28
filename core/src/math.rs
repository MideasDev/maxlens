// SPDX-FileCopyrightText: 2026 MaxLens contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Small affine math kit (column vectors, f64).
pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, s: f64) -> V3 { [a[0] * s, a[1] * s, a[2] * s] }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f64 { dot(a, a).sqrt() }
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
pub fn lerp(a: V3, b: V3, t: f64) -> V3 { add(a, mul(sub(b, a), t)) }

/// 3×4 affine matrix, `m[row][col]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [[f64; 4]; 3]);

impl Mat {
    pub const ID: Mat = Mat([[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]]);
    pub fn translate(t: V3) -> Mat {
        let mut m = Mat::ID;
        for i in 0..3 { m.0[i][3] = t[i] }
        m
    }
    pub fn scale(s: V3) -> Mat {
        Mat([[s[0], 0., 0., 0.], [0., s[1], 0., 0.], [0., 0., s[2], 0.]])
    }
    /// Quaternion `x y z w`.
    pub fn quat(q: [f64; 4]) -> Mat {
        let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
        if n < 1e-9 { return Mat::ID }
        let [x, y, z, w] = q.map(|v| v / n);
        Mat([
            [1. - 2. * (y * y + z * z), 2. * (x * y - z * w), 2. * (x * z + y * w), 0.],
            [2. * (x * y + z * w), 1. - 2. * (x * x + z * z), 2. * (y * z - x * w), 0.],
            [2. * (x * z - y * w), 2. * (y * z + x * w), 1. - 2. * (x * x + y * y), 0.],
        ])
    }
    pub fn rot(axis: usize, a: f64) -> Mat {
        let mut q = [0., 0., 0., (a / 2.).cos()];
        q[axis] = (a / 2.).sin();
        Mat::quat(q)
    }
    /// At `p`, looking at `q` along −Z with Z up.
    pub fn aim(p: V3, q: V3) -> Option<Mat> {
        let z = norm(sub(p, q));
        if len(z) < 0.5 { return None }
        let mut x = norm(cross([0., 0., 1.], z));
        if len(x) < 0.5 { x = [1., 0., 0.] }
        let y = cross(z, x);
        let mut w = Mat::translate(p);
        for r in 0..3 { w.0[r][0] = x[r]; w.0[r][1] = y[r]; w.0[r][2] = z[r] }
        Some(w)
    }
    /// The matrix for normals: inverse transpose, without translation.
    pub fn normals(&self) -> Mat {
        self.inv().map(|i| { let mut m = Mat::ID; for r in 0..3 { for c in 0..3 { m.0[r][c] = i.0[c][r] } } m }).unwrap_or(Mat::ID)
    }
    pub fn mul(&self, o: &Mat) -> Mat {
        let mut r = [[0.; 4]; 3];
        for i in 0..3 {
            for j in 0..4 {
                r[i][j] = (0..3).map(|k| self.0[i][k] * o.0[k][j]).sum::<f64>() + if j == 3 { self.0[i][3] } else { 0. };
            }
        }
        Mat(r)
    }
    pub fn pt(&self, p: V3) -> V3 {
        let m = &self.0;
        [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
    }
    pub fn dir(&self, p: V3) -> V3 {
        let m = &self.0;
        [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2])
    }
    pub fn col(&self, c: usize) -> V3 { [self.0[0][c], self.0[1][c], self.0[2][c]] }
    pub fn det(&self) -> f64 { dot(cross(self.col(0), self.col(1)), self.col(2)) }
    pub fn inv(&self) -> Option<Mat> {
        let d = self.det();
        if d.abs() < 1e-300 || !d.is_finite() { return None }
        let (a, b, c) = (self.col(0), self.col(1), self.col(2));
        let r = [mul(cross(b, c), 1. / d), mul(cross(c, a), 1. / d), mul(cross(a, b), 1. / d)];
        let t = self.col(3);
        let mut m = [[0.; 4]; 3];
        for i in 0..3 {
            m[i][..3].copy_from_slice(&r[i]);
            m[i][3] = -dot(r[i], t);
        }
        Some(Mat(m))
    }
    /// Matrix3 rows as stored by 3ds Max (row vectors) to a column-vector matrix.
    pub fn from_rows(f: &[f32]) -> Mat {
        let mut m = [[0.; 4]; 3];
        for r in 0..4 { for c in 0..3 { m[c][r] = f[r * 3 + c] as f64 } }
        Mat(m)
    }
    pub fn finite(&self) -> bool { self.0.iter().flatten().all(|v| v.is_finite()) }
    pub fn is_id(&self) -> bool {
        self.0.iter().flatten().zip(Mat::ID.0.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-9)
    }
    /// Column-major 4×4, as glTF, FBX and OpenGL want it.
    pub fn cols16(&self) -> [f64; 16] {
        let m = &self.0;
        let mut o = [0.; 16];
        for c in 0..4 { for r in 0..3 { o[c * 4 + r] = m[r][c] } }
        o[15] = 1.;
        o
    }
    /// Split into translation, rotation (x y z w) and scale. `None` when sheared.
    pub fn trs(&self) -> Option<(V3, [f64; 4], V3)> {
        let mut s = [len(self.col(0)), len(self.col(1)), len(self.col(2))];
        if s.iter().any(|v| *v < 1e-12) { return None }
        if self.det() < 0. { s[2] = -s[2] }
        let c = [mul(self.col(0), 1. / s[0]), mul(self.col(1), 1. / s[1]), mul(self.col(2), 1. / s[2])];
        if dot(c[0], c[1]).abs() > 1e-5 || dot(c[0], c[2]).abs() > 1e-5 || dot(c[1], c[2]).abs() > 1e-5 { return None }
        let m = |r: usize, k: usize| c[k][r];
        let t = m(0, 0) + m(1, 1) + m(2, 2);
        let q = if t > 0. {
            let k = (t + 1.).sqrt() * 2.;
            [(m(2, 1) - m(1, 2)) / k, (m(0, 2) - m(2, 0)) / k, (m(1, 0) - m(0, 1)) / k, k / 4.]
        } else if m(0, 0) > m(1, 1) && m(0, 0) > m(2, 2) {
            let k = (1. + m(0, 0) - m(1, 1) - m(2, 2)).sqrt() * 2.;
            [k / 4., (m(0, 1) + m(1, 0)) / k, (m(0, 2) + m(2, 0)) / k, (m(2, 1) - m(1, 2)) / k]
        } else if m(1, 1) > m(2, 2) {
            let k = (1. + m(1, 1) - m(0, 0) - m(2, 2)).sqrt() * 2.;
            [(m(0, 1) + m(1, 0)) / k, k / 4., (m(1, 2) + m(2, 1)) / k, (m(0, 2) - m(2, 0)) / k]
        } else {
            let k = (1. + m(2, 2) - m(0, 0) - m(1, 1)).sqrt() * 2.;
            [(m(0, 2) + m(2, 0)) / k, (m(1, 2) + m(2, 1)) / k, k / 4., (m(1, 0) - m(0, 1)) / k]
        };
        Some((self.col(3), q, s))
    }
}
