//! Where the popup opens when uti places it itself (Windows, Wayland
//! layer shell): at the pointer, kept inside the monitor's work area

/// A rectangle (physical pixels on Windows, logical on Wayland).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Top-left corner for content of `size` (width, height) opened at
/// `pointer`, shifted so it stays inside `work_area`.
pub fn place(pointer: (i32, i32), size: (i32, i32), work_area: Rect) -> (i32, i32) {
    let axis = |pos: i32, len: i32, start: i32, end: i32| pos.min(end - len).max(start);
    (
        axis(pointer.0, size.0, work_area.left, work_area.right),
        axis(pointer.1, size.1, work_area.top, work_area.bottom),
    )
}

/// Layer-shell margins (left, top) from the corner of `monitor` for a
/// window whose visible part of `size` opens at `pointer`, where the window
/// surface starts `shadow` (x, y) before its visible part.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn layer_margins(
    pointer: (i32, i32),
    size: (i32, i32),
    shadow: (i32, i32),
    monitor: Rect,
) -> (i32, i32) {
    let (x, y) = place(pointer, size, monitor);
    (x - monitor.left - shadow.0, y - monitor.top - shadow.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    #[test]
    fn opens_at_the_pointer() {
        assert_eq!(place((100, 200), (400, 500), AREA), (100, 200));
    }

    #[test]
    fn shifts_left_and_up_near_the_bottom_right() {
        assert_eq!(place((1800, 1000), (400, 500), AREA), (1520, 540));
    }

    #[test]
    fn respects_a_monitor_left_of_the_primary() {
        let left = Rect {
            left: -1280,
            top: 0,
            right: 0,
            bottom: 1000,
        };
        assert_eq!(place((-100, 900), (400, 500), left), (-400, 500));
    }

    #[test]
    fn larger_than_the_area_sticks_to_the_top_left() {
        assert_eq!(place((10, 10), (3000, 2000), AREA), (0, 0));
    }

    #[test]
    fn layer_margins_count_from_the_monitor_corner() {
        let right = Rect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        assert_eq!(layer_margins((2000, 100), (400, 500), (0, 0), right), (80, 100));
    }

    #[test]
    fn layer_margins_leave_room_for_the_shadow() {
        assert_eq!(layer_margins((100, 200), (400, 500), (12, 8), AREA), (88, 192));
    }

    #[test]
    fn layer_margins_keep_the_window_inside() {
        assert_eq!(layer_margins((1900, 1030), (400, 500), (0, 0), AREA), (1520, 540));
    }
}
