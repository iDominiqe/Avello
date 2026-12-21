use super::*;

#[test]
fn all_edges_and_negative_monitor_coordinates() {
    for right in [false, true] {
        for (left, top, width, height) in [
            (0, 0, 1280, 720),
            (-1920, -300, 1920, 1040),
            (1660, 0, 820, 480),
        ] {
            let work = RECT {
                left,
                top,
                right: left + width,
                bottom: top + height,
            };
            for dx in [-80, 0, 35, width / 2, width - 1, width + 20] {
                for dy in [-50, 0, 80, height - 1, height + 120] {
                    for (w, h) in [(290, 180), (510, 440), (width, height)] {
                        let anchor = Anchor {
                            point: POINT {
                                x: left + dx,
                                y: top + dy,
                            },
                            right,
                        };
                        let pos = anchor.place(work, w, h);
                        assert!((left..=work.right - w).contains(&pos.x));
                        assert!((top..=work.bottom - h).contains(&pos.y));
                    }
                }
            }
        }
    }
}

#[test]
fn arrows_wrap_and_skip_disabled_commands() {
    let entries = rows(&[
        ("Тип", A::None),
        ("Первый", A::New),
        ("", A::None),
        ("Другой", A::Page(2)),
        ("Нет", A::None),
    ]);
    assert_eq!(step(&entries, None, true), Some(1));
    assert_eq!(step(&entries, None, false), Some(3));
    assert_eq!(step(&entries, Some(1), true), Some(3));
    assert_eq!(step(&entries, Some(3), true), Some(1));
    assert_eq!(step(&entries, Some(1), false), Some(3));
    assert_eq!(step(&entries[..1], None, false), None);
    assert_eq!(step(&[], None, true), None);
}

#[test]
fn caption_and_shortcut_are_independent() {
    let r = Row::new("✓  Стандартная\tCtrl+Shift+Y", A::Item(3));
    assert!(r.checked && r.enabled());
    assert_eq!(r.title, "Стандартная");
    assert_eq!(r.hint, "Ctrl+Shift+Y");
    assert_eq!(r.action, A::Item(3));
}

#[test]
fn frame_hit_testing_scroll_and_real_font_measurement() {
    unsafe {
        let h = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            640,
            480,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!h.is_null());
        let entries = rows(&[
            ("Открыть", A::New),
            ("", A::None),
            ("Недоступно", A::None),
            (
                "Предварительная загрузка страниц и документов\tCtrl+Shift+T",
                A::Page(2),
            ),
        ]);
        let anchor = Anchor {
            point: POINT { x: 100, y: 100 },
            right: false,
        };
        let short = surface::Frame::new(h, &entries[..1], anchor, None).unwrap();
        let long = surface::Frame::new(h, &entries, anchor, None).unwrap();
        assert!(long.panel_width() > short.panel_width());
        assert_eq!(long.middle_of(0), Some(0));
        assert_eq!(long.middle_of(1), None);
        assert_eq!(long.middle_of(2), None);
        assert_eq!(long.middle_of(3), Some(3));
        let list = rows(&vec![("Строка", A::New); 500]);
        let mut menu = surface::Frame::new(h, &list, anchor, None).unwrap();
        menu.selected = Some(499);
        menu.reveal();
        assert!(menu.offset > 0);
        assert_eq!(menu.middle_of(499), Some(499));
        assert_eq!(menu.middle_of(0), None);
        menu.page(false);
        assert!(menu.selected.is_some_and(|n| n < 499));
        menu.selected = Some(0);
        menu.reveal();
        assert_eq!(menu.offset, 0);
        DestroyWindow(h);
    }
}
