//! T042: reading OS accent and contrast values.

use rooty_app::os_appearance::rgb_from_unit;
use rooty_app::theme::Rgb;

#[test]
fn unit_components_convert_and_out_of_range_means_unset() {
    assert_eq!(rgb_from_unit(0.0, 0.5, 1.0), Some(Rgb(0, 128, 255)));
    // The portal reports "no accent" as values outside 0..1.
    assert_eq!(rgb_from_unit(-1.0, -1.0, -1.0), None);
    assert_eq!(rgb_from_unit(0.2, 1.5, 0.2), None);
    assert_eq!(rgb_from_unit(f64::NAN, 0.0, 0.0), None);
}

#[cfg(target_os = "linux")]
mod portal {
    use rooty_app::os_appearance::{OsExtras, linux_apply};
    use rooty_app::theme::Rgb;
    use zbus::{Structure, Variant};

    fn accent(r: f64, g: f64, b: f64) -> Variant<'static> {
        Variant::Structure(Structure::from((r, g, b)))
    }

    #[test]
    fn accent_and_contrast_are_read_and_changes_reported() {
        let mut x = OsExtras::default();
        assert!(linux_apply(&mut x, "accent-color", &accent(0.2, 0.4, 0.6)));
        assert_eq!(x.accent, Some(Rgb(51, 102, 153)));
        assert!(
            !linux_apply(&mut x, "accent-color", &accent(0.2, 0.4, 0.6)),
            "same value"
        );
        assert!(linux_apply(&mut x, "contrast", &Variant::U32(1)));
        assert!(x.high_contrast);
        assert!(linux_apply(&mut x, "contrast", &Variant::U32(0)));
        assert!(!x.high_contrast);
    }

    #[test]
    fn wrapped_and_unset_values() {
        let mut x = OsExtras::default();
        let wrapped = Variant::Variant(Box::new(Variant::Variant(Box::new(accent(1.0, 0.0, 0.0)))));
        assert!(linux_apply(&mut x, "accent-color", &wrapped));
        assert_eq!(x.accent, Some(Rgb(255, 0, 0)));
        assert!(linux_apply(
            &mut x,
            "accent-color",
            &accent(-1.0, -1.0, -1.0)
        ));
        assert_eq!(x.accent, None);
        assert!(
            !linux_apply(&mut x, "color-scheme", &Variant::U32(1)),
            "handled by GPUI"
        );
    }
}
