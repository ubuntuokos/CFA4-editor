use super::*;

/// A camera with two formats' worth of answers and a handful of controls.
struct Fake {
    /// (id, type, flags, min, max, name)
    controls: Vec<(u32, u32, u32, i64, i64, &'static str)>,
    stuck: bool,
}

fn einval() -> io::Error {
    io::Error::from_raw_os_error(libc::EINVAL)
}

fn write_text(b: &mut [u8], at: usize, s: &str) {
    b[at..at + s.len()].copy_from_slice(s.as_bytes());
}

impl Ioctl for Fake {
    fn call(&self, request: u32, b: &mut [u8]) -> io::Result<()> {
        assert_eq!(b.len(), ((request >> 16) & 0x3fff) as usize, "structure size of {request:#x}");
        match request {
            req::QUERYCAP => {
                write_text(b, 0, "uvcvideo");
                write_text(b, 16, "Test Cam");
                put(b, 84, CAP_DEVICE_CAPS);
                put(b, 88, CAP_VIDEO_CAPTURE);
            }
            req::ENUM_FMT => {
                if u32_at(b, 0) > 0 {
                    return Err(einval());
                }
                write_text(b, 12, "Motion-JPEG");
                put(b, 44, u32::from_le_bytes(*b"MJPG"));
            }
            req::ENUM_FRAMESIZES => {
                if u32_at(b, 0) > 0 {
                    return Err(einval());
                }
                for (at, v) in [(8, SIZE_DISCRETE), (12, 1920), (16, 1080)] {
                    put(b, at, v);
                }
            }
            req::ENUM_FRAMEINTERVALS => {
                let index = u32_at(b, 0);
                if index > 1 {
                    return Err(einval());
                }
                // 1/30 s, then an interval with a zero denominator that must be dropped
                for (at, v) in [(16, SIZE_DISCRETE), (20, 1), (24, if index == 0 { 30 } else { 0 })] {
                    put(b, at, v);
                }
            }
            req::QUERY_EXT_CTRL => {
                let after = u32_at(b, 0) & !(NEXT_CTRL | NEXT_COMPOUND);
                let next = self.controls.iter().find(|c| self.stuck || c.0 > after).ok_or_else(einval)?;
                put(b, 0, next.0);
                put(b, 4, next.1);
                put(b, 72, next.2);
                b[40..48].copy_from_slice(&next.3.to_ne_bytes());
                b[48..56].copy_from_slice(&next.4.to_ne_bytes());
                put(b, 76, 8);
                write_text(b, 8, next.5);
            }
            req::QUERYMENU => {
                // index 1 is a hole
                if u32_at(b, 4) == 1 {
                    return Err(einval());
                }
                write_text(b, 8, if u32_at(b, 4) == 0 { "Disabled" } else { "50 Hz" });
            }
            _ => return Err(einval()),
        }
        Ok(())
    }

    fn value(&self, id: u32, payload: Option<usize>) -> io::Result<RawValue> {
        match (id, payload) {
            (_, Some(n)) => {
                let mut v = vec![0u8; n];
                write_text(&mut v, 0, "abc");
                Ok(RawValue::Bytes(v))
            }
            (99, _) => Err(io::Error::from_raw_os_error(libc::EIO)),
            // a negative 32-bit value with rubbish in the upper half
            (10, _) => Ok(RawValue::Number(0x0000_0001_ffff_fff6)),
            _ => Ok(RawValue::Number(2)),
        }
    }

    fn set(&self, _: u32, _: &RawValue) -> io::Result<()> {
        Ok(())
    }
}

fn fake() -> Fake {
    Fake {
        controls: vec![
            (5, 6, 0, 0, 0, "User Controls"),
            (10, 1, 0, -64, 64, "Brightness"),
            (20, 3, 0x10, 0, 2, "Power Line Frequency"),
            (30, 7, 0x4, 0, 7, "Label"),
            (40, 4, 0, 0, 0, "Reset"),
            (50, 0x0100, 0x100, 0, 0, "Compound"),
            (99, 1, 0, 0, 1, "Broken"),
        ],
        stuck: false,
    }
}

#[test]
fn info_and_formats_are_read() {
    let i = info(&fake()).unwrap();
    assert_eq!((i.driver.as_str(), i.card.as_str(), i.capture), ("uvcvideo", "Test Cam", true));
    let f = formats(&fake()).unwrap();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].pixel_format, "MJPG");
    assert_eq!(f[0].sizes, vec![Size { width: 1920, height: 1080, range: false, fps: vec![Rate { num: 30, den: 1 }] }]);
}

#[test]
fn controls_keep_their_types_flags_menus_and_values() {
    let c = controls(&fake()).unwrap();
    let names: Vec<&str> = c.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Brightness", "Power Line Frequency", "Label", "Reset", "Compound", "Broken"]);
    assert_eq!((c[0].value.clone(), c[0].min), (Some(Value::Number(-10)), -64));
    assert!(c[1].inactive && !c[1].read_only);
    assert_eq!(c[1].menu.iter().map(|m| (m.index, m.label.as_str())).collect::<Vec<_>>(), [(0, "Disabled"), (2, "50 Hz")]);
    assert_eq!((c[2].value.clone(), c[2].read_only), (Some(Value::Text("abc".into())), true));
    assert_eq!((c[3].kind, c[3].value.clone()), (Kind::Button, None));
    assert_eq!((c[4].kind, c[4].value.clone()), (Kind::Other, None));
    assert_eq!(c[5].value, None, "an unreadable control stays listed");
}

#[test]
fn a_driver_that_does_not_advance_ends_the_list() {
    let mut f = fake();
    f.stuck = true;
    f.controls = vec![(10, 1, 0, 0, 1, "Same")];
    assert_eq!(controls(&f).unwrap().len(), 1);
}

#[test]
fn a_disconnected_camera_is_an_error() {
    struct Gone;
    impl Ioctl for Gone {
        fn call(&self, _: u32, _: &mut [u8]) -> io::Result<()> {
            Err(io::Error::from_raw_os_error(libc::ENODEV))
        }
        fn value(&self, _: u32, _: Option<usize>) -> io::Result<RawValue> {
            Err(io::Error::from_raw_os_error(libc::ENODEV))
        }
        fn set(&self, _: u32, _: &RawValue) -> io::Result<()> {
            Err(io::Error::from_raw_os_error(libc::ENODEV))
        }
    }
    assert!(controls(&Gone).is_err() && formats(&Gone).is_err());
}

#[test]
fn a_file_that_is_no_camera_is_an_error() {
    assert!(info(&Device::open(Path::new("/dev/null")).unwrap()).is_err());
}

#[test]
fn structures_match_the_kernel_headers() {
    // sizes printed by a C program against linux/videodev2.h (x86_64)
    assert_eq!((size_of::<ExtControl>(), size_of::<ExtControls>()), (20, 32));
    assert_eq!(std::mem::offset_of!(ExtControl, value), 12);
    assert_eq!(std::mem::offset_of!(ExtControls, controls), 24);
    for (request, size) in [
        (req::QUERYCAP, 104),
        (req::ENUM_FMT, 64),
        (req::ENUM_FRAMESIZES, 44),
        (req::ENUM_FRAMEINTERVALS, 52),
        (req::QUERY_EXT_CTRL, 232),
        (req::QUERYMENU, 44),
        (req::G_EXT_CTRLS, 32),
        (req::S_EXT_CTRLS, 32),
    ] {
        assert_eq!((request >> 16) & 0x3fff, size);
    }
}

#[test]
fn usb_identity_comes_from_the_parent_of_the_interface() {
    let root = std::env::temp_dir().join(format!("cfa4-v4l2-{}", std::process::id()));
    let usb = root.join("sys/devices/usb1/1-2");
    std::fs::create_dir_all(usb.join("1-2:1.0")).unwrap();
    std::fs::create_dir_all(root.join("sys/class/video4linux/video0")).unwrap();
    std::os::unix::fs::symlink(usb.join("1-2:1.0"), root.join("sys/class/video4linux/video0/device")).unwrap();
    std::fs::write(usb.join("idVendor"), "046d\n").unwrap();
    std::fs::write(usb.join("idProduct"), "0825\n").unwrap();
    std::fs::write(usb.join("serial"), "ABC\n").unwrap();
    let id = usb_identity(&root, "video0").unwrap();
    assert_eq!((id.vendor_id.as_str(), id.product_id.as_str(), id.serial.as_str()), ("046d", "0825", "ABC"));
    assert_eq!(usb_identity(&root, "video1"), None);
    std::fs::remove_dir_all(&root).unwrap();
}
