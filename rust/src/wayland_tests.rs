use super::*;

#[test]
fn alt_f4_accepts_lock_modifiers_but_not_other_shortcuts() {
    for modifiers in [8, 10, 24, 26] { assert!(board_close_key(62, modifiers)); }
    for modifiers in [0, 9, 12, 72, 136] { assert!(!board_close_key(62, modifiers)); }
    assert!(!board_close_key(63, 8));
}

#[test]
fn scaling_uses_only_available_protocols() {
    assert_eq!(render_scale(1.25, true, 6), 1.25);
    assert_eq!(render_scale(1.75, false, 4), 2.0);
    assert_eq!(render_scale(2.0, false, 2), 1.0);
    assert_eq!(render_scale(f64::NAN, true, 6), 1.0);
}

#[test]
fn shm_dimensions_reject_protocol_overflow() {
    assert_eq!(shm_layout(1920, 1080), Some((7680, 8_294_400)));
    for (w, h) in [(0, 10), (10, -1), (i32::MAX, 2), (32768, 32768)] {
        assert!(shm_layout(w, h).is_none(), "{w} x {h}");
    }
}

#[test]
fn dirty_rect_copy_leaves_the_rest_of_the_pool_alone() {
    let mut dst = vec![0u8; 4 * 4 * 4];
    let mut src = vec![0u8; 4 * 4 * 4];
    for pixel in src.chunks_exact_mut(4) {
        pixel.copy_from_slice(&[1, 2, 3, 4]);
    }
    copy_rect(&mut dst, &src, 4, 4, (1, 1, 3, 3));
    // 区域外保持原样
    assert_eq!(&dst[0..4], &[0, 0, 0, 0]);
    assert_eq!(&dst[3 * 4..3 * 4 + 4], &[0, 0, 0, 0]);
    // 区域内按 BGRA 写回，且右/下边界不越界
    assert_eq!(&dst[(1 * 4 + 1) * 4..(1 * 4 + 1) * 4 + 4], &[3, 2, 1, 4]);
    assert_eq!(&dst[(2 * 4 + 2) * 4..(2 * 4 + 2) * 4 + 4], &[3, 2, 1, 4]);
    assert_eq!(&dst[(1 * 4 + 3) * 4..(1 * 4 + 3) * 4 + 4], &[0, 0, 0, 0]);
    // 越界矩形直接忽略，不 panic
    copy_rect(&mut dst, &src, 4, 4, (10, 10, 20, 20));
    copy_rect(&mut dst, &src, 4, 4, (-5, -5, 2, 2));
    assert_eq!(&dst[0..4], &[3, 2, 1, 4]);
}

fn pool() -> (PreparedWayland, ShmFrames) {
    assert_eq!(std::env::var("SIDERA_TEST_ISOLATED").as_deref(), Ok("1"),
               "Run through tools/test_rust.py --wayland in its private compositor");
    let prepared = prepare().unwrap();
    let frames = ShmFrames::new(&prepared.shm);
    (prepared, frames)
}

fn pixels(frames: &mut ShmFrames, slot: usize) -> Vec<u8> {
    frames.slots[slot].as_mut().unwrap().pool.mmap().to_vec()
}

/// 真实路径里 `present` 会登记脏区；测试直接调 `write_frame`，这里补上同样的登记。
fn mark(frames: &mut ShmFrames, pm: &Pixmap) {
    frames.mark(0, 0, pm.width() as i32, pm.height() as i32);
}

#[test]
#[ignore = "requires an isolated layer-shell Wayland compositor"]
fn busy_storage_is_untouched_and_release_catches_up() {
    let (prepared, mut frames) = pool();
    let qh = prepared.event_queue.handle();
    let mut canvas = Pixmap::new(4, 3).unwrap();
    canvas.data_mut()[0..4].copy_from_slice(&[255, 0, 0, 255]);
    mark(&mut frames, &canvas);
    let first = frames.write_frame(&canvas, &qh).unwrap().unwrap().clone();
    let saved_first = pixels(&mut frames, 0);
    canvas.data_mut()[4..8].copy_from_slice(&[0, 255, 0, 255]);
    mark(&mut frames, &canvas);
    let second = frames.write_frame(&canvas, &qh).unwrap().unwrap().clone();
    let saved_second = pixels(&mut frames, 1);
    assert_eq!(pixels(&mut frames, 0), saved_first);
    canvas.data_mut()[8..12].copy_from_slice(&[0, 0, 255, 255]);
    mark(&mut frames, &canvas);
    assert!(frames.write_frame(&canvas, &qh).unwrap().is_none());
    assert_eq!(pixels(&mut frames, 0), saved_first);
    assert_eq!(pixels(&mut frames, 1), saved_second);
    // Simulate delayed compositor acknowledgements. These buffers are never
    // attached by this storage test, so no live compositor owns their bytes.
    frames.release(&first);
    mark(&mut frames, &canvas);
    assert_eq!(frames.write_frame(&canvas, &qh).unwrap(), Some(&first));
    assert_eq!(&pixels(&mut frames, 0)[..12],
               &[0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255]);
    assert_eq!(pixels(&mut frames, 1), saved_second);
    frames.release(&second);
    mark(&mut frames, &canvas);
    frames.write_frame(&canvas, &qh).unwrap().unwrap();
    assert_eq!(pixels(&mut frames, 0), pixels(&mut frames, 1));
}

fn output_map(width: f64, height: f64, rotation: u8) -> OutputTouchMap {
    OutputTouchMap {
        width, height, origin_x: 0.0, origin_y: 0.0, rotation, workspace: None,
    }
}

#[test]
fn evdev_size_matches_wl_touch_on_plain_and_rotated_outputs() {
    let mut active = HashMap::new();
    active.insert(0, (0.25, 0.5, 0.05));
    // 1920 wide, major fraction 5% -> 96 logical pixels.
    assert_eq!(nearest_wayland_major(&active, 480, 540, output_map(1920.0, 1080.0, 0)), Some(96.0));
    assert_eq!(nearest_wayland_major(&active, 480, 540, output_map(1920.0, 1080.0, 2)), None);
    // Rotated 90°: raw (u,v) -> ((1-v)*w, u*h), size follows the raw X axis (height).
    assert_eq!(nearest_wayland_major(&active, 540, 480, output_map(1080.0, 1920.0, 1)), Some(96.0));
    assert_eq!(nearest_wayland_major(&active, 900, 700, output_map(1080.0, 1920.0, 1)), None);
}

#[test]
fn evdev_size_rejects_unrelated_contacts_outside_the_match_guard() {
    let mut active = HashMap::new();
    active.insert(7, (0.25, 0.5, 0.05));
    active.insert(8, (0.6, 0.6, 0.0));
    assert_eq!(nearest_wayland_major(&active, 600, 540, output_map(1920.0, 1080.0, 0)), None);
    assert_eq!(nearest_wayland_major(&HashMap::new(), 480, 540, output_map(1920.0, 1080.0, 0)), None);
}

#[test]
fn evdev_size_aligns_workspace_mapping_across_outputs() {
    let mut active = HashMap::new();
    active.insert(0, (0.75, 0.5, 0.05));
    let map = OutputTouchMap {
        width: 1920.0, height: 1080.0, origin_x: 1920.0, origin_y: 0.0, rotation: 0,
        workspace: Some((0.0, 0.0, 3840.0, 1080.0)),
    };
    // Raw 75% across the 3840px workspace lands at x=960 on the right output.
    assert_eq!(nearest_wayland_major(&active, 960, 540, map), Some(192.0));
    assert_eq!(nearest_wayland_major(&active, 2880, 540, map), None);
}

#[test]
fn plasma_active_window_only_marks_wps_presentations_as_foreground() {
    let active = 0x1;
    let wps = "演示文稿1 - WPS 演示";
    assert!(plasma_window_is_active_wps(active, "wps-office-wpp", "", "", wps));
    assert!(plasma_window_is_active_wps(active, "wpsoffice", "", "", wps));
    assert!(plasma_window_is_active_wps(active, "", "wpp", "Wpp", wps));
    assert!(!plasma_window_is_active_wps(0, "wps-office-wpp", "", "", wps),
        "a background WPS slideshow must not change the toolbar");
    assert!(!plasma_window_is_active_wps(active, "wpsoffice", "", "", "文档1 - WPS 文字"),
        "an active Writer window is not a presentation");
    assert!(!plasma_window_is_active_wps(active, "libreoffice-impress", "", "", "Slides"));
}

#[test]
fn output_transform_controls_touch_rotation() {
    use wayland_client::protocol::wl_output::Transform;
    assert_eq!(touch_rotation(Transform::Normal), 0);
    assert_eq!(touch_rotation(Transform::_90), 1);
    assert_eq!(touch_rotation(Transform::Flipped180), 2);
    assert_eq!(touch_rotation(Transform::Flipped270), 3);
}

#[test]
#[ignore = "requires an isolated layer-shell Wayland compositor"]
fn resize_keeps_busy_pools_alive_until_their_release() {
    let (prepared, mut frames) = pool();
    let qh = prepared.event_queue.handle();
    let mut small = Pixmap::new(3, 2).unwrap();
    small.fill(tiny_skia::Color::from_rgba8(20, 40, 60, 255));
    mark(&mut frames, &small);
    let first = frames.write_frame(&small, &qh).unwrap().unwrap().clone();
    mark(&mut frames, &small);
    let second = frames.write_frame(&small, &qh).unwrap().unwrap().clone();
    let old = pixels(&mut frames, 1);
    let mut large = Pixmap::new(8, 6).unwrap();
    large.fill(tiny_skia::Color::from_rgba8(90, 100, 110, 255));
    mark(&mut frames, &large);
    assert!(frames.write_frame(&large, &qh).unwrap().is_none());
    assert_eq!(pixels(&mut frames, 0), old);
    frames.release(&first);
    mark(&mut frames, &large);
    let replacement = frames.write_frame(&large, &qh).unwrap().unwrap().clone();
    assert_ne!(replacement, first);
    assert_eq!(frames.slots[0].as_ref().unwrap().dims, (8, 6));
    assert_eq!(pixels(&mut frames, 1), old);
    assert_eq!(frames.slots[1].as_ref().unwrap().dims, (3, 2));
    frames.release(&first); // A stale identity cannot release a newer generation.
    assert!(frames.slots[0].as_ref().unwrap().busy);
    frames.release(&second);
    mark(&mut frames, &large);
    frames.write_frame(&large, &qh).unwrap().unwrap();
    assert_eq!(pixels(&mut frames, 0), pixels(&mut frames, 1));
    assert_eq!(frames.slots.iter().flatten().count(), 2);
}
