//! A rolling distro links these functions to the version its own glibc just
//! got, and the app would not open on any other. The old versions exist
//! everywhere: `scripts/make-release.sh` checks that nothing newer slipped in.

macro_rules! antigas {
    ($($f:literal)*) => {
        $(#[cfg(all(target_arch = "x86_64", target_env = "gnu"))]
        std::arch::global_asm!(
            concat!(".symver linchat_", $f, ", ", $f, "@GLIBC_2.2.5"),
            concat!(".globl ", $f),
            // Exported, the old version would be found here and call itself.
            concat!(".hidden ", $f),
            concat!(".type ", $f, ", @function"),
            concat!($f, ": jmp *linchat_", $f, "@GOTPCREL(%rip)"),
            options(att_syntax)
        );)*
    };
}

antigas!("acosf" "acoshf" "asinf" "atan2f" "cosh" "coshf" "log10f" "sinh" "sinhf");

#[cfg(test)]
mod tests {
    #[test]
    fn old_versions_answer() {
        let um = std::hint::black_box(1.0_f64);
        assert!((um.cosh().powi(2) - um.sinh().powi(2) - 1.0).abs() < 1e-12);
        let meio = std::hint::black_box(0.5_f32);
        assert!((meio.asin() + meio.acos() - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((meio.sinh().atan2(meio.cosh()) - meio.tanh().atan()).abs() < 1e-6);
        assert!((meio.cosh().acosh() - meio).abs() < 1e-3);
        assert_eq!(std::hint::black_box(100.0_f32).log10(), 2.0);
    }
}
