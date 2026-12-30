//! Al posto di `g2p` per il lettore di QR (`rqrr`): gli stessi conti, ma moltiplicando sul momento invece che con
//! 130 KB di tabelle dentro il programma. C'è solo quello che `rqrr` usa.
use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Sub, SubAssign};

pub trait GaloisField:
    Copy + PartialEq + Eq + Add<Output = Self> + AddAssign + Sub<Output = Self> + SubAssign + Mul<Output = Self> + MulAssign + Div<Output = Self>
{
    const SIZE: usize;
    const ZERO: Self;
    const ONE: Self;
    const GENERATOR: Self;
    fn pow(self, mut p: usize) -> Self {
        let (mut out, mut x) = (Self::ONE, self);
        while p > 0 {
            if p & 1 == 1 { out *= x; }
            x *= x;
            p >>= 1;
        }
        out
    }
}

/// Moltiplica due numeri come polinomi e riduce con `modulus`, che ha grado `bits`.
pub const fn times(mut a: u32, mut b: u32, bits: u32, modulus: u32) -> u32 {
    let mut out = 0;
    while b > 0 {
        if b & 1 == 1 { out ^= a; }
        a <<= 1;
        if a >> bits & 1 == 1 { a ^= modulus; }
        b >>= 1;
    }
    out
}

#[macro_export]
macro_rules! g2p {
    ($name:ident, $bits:expr, modulus: $modulus:expr) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
        pub struct $name(pub u8);
        impl From<u8> for $name { fn from(v: u8) -> Self { $name(v) } }
        impl From<$name> for u8 { fn from(v: $name) -> u8 { v.0 } }
        impl ::std::ops::Add for $name { type Output = Self; fn add(self, o: Self) -> Self { $name(self.0 ^ o.0) } }
        impl ::std::ops::Sub for $name { type Output = Self; fn sub(self, o: Self) -> Self { $name(self.0 ^ o.0) } }
        impl ::std::ops::Mul for $name { type Output = Self; fn mul(self, o: Self) -> Self { $name($crate::times(self.0 as u32, o.0 as u32, $bits, $modulus) as u8) } }
        // L'inverso di x è x elevato a (elementi - 2)
        impl ::std::ops::Div for $name { type Output = Self; fn div(self, o: Self) -> Self { assert!(o.0 != 0, "divisione per zero"); self * $crate::GaloisField::pow(o, (1 << $bits) - 2) } }
        impl ::std::ops::AddAssign for $name { fn add_assign(&mut self, o: Self) { *self = *self + o; } }
        impl ::std::ops::SubAssign for $name { fn sub_assign(&mut self, o: Self) { *self = *self - o; } }
        impl ::std::ops::MulAssign for $name { fn mul_assign(&mut self, o: Self) { *self = *self * o; } }
        impl $crate::GaloisField for $name {
            const SIZE: usize = 1 << $bits;
            const ZERO: Self = $name(0);
            const ONE: Self = $name(1);
            const GENERATOR: Self = $name(2);
        }
    };
}

#[cfg(test)]
mod tests {
    use super::GaloisField;
    g2p!(GF16, 4, modulus: 0b1_0011);
    g2p!(GF256, 8, modulus: 0b1_0001_1101);
    #[test]
    fn i_conti_tornano() {
        // Dalla documentazione di g2p
        assert_eq!(GF16(5) * GF16(4), GF16(7));
        assert_eq!(GF16(5) / GF16(7), GF16(1) / GF16(4));
        // 2 genera tutti gli elementi, e dividere disfa la moltiplicazione
        let all: std::collections::HashSet<u8> = (0..255).map(|n| GF256::GENERATOR.pow(n).0).collect();
        assert_eq!(all.len(), 255);
        for a in 0..=255u8 { for b in 1..=255u8 { assert_eq!(GF256(a) * GF256(b) / GF256(b), GF256(a)); } }
        assert_eq!(GF256(2).pow(8), GF256(0x1D));
    }
}
