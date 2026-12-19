// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! The icons: bold, rounded shapes in a 24 by 24 box, drawn as lines with round ends and as filled parts.

#[derive(Clone, Copy, PartialEq)]
pub struct Icon {
    pub stroke: &'static str,
    pub fill: &'static str,
    pub mirror: bool,
    pub weight: f32,
}

/// The mark, in a box of 185.244 by 169 that starts at (-92.622, -102).
pub const MARK: &str = "M 42.000 -8.083 L 74.622 10.751 A 28.0 28.0 0 0 1 46.622 59.249 L 14.000 40.415 A 28.0 28.0 0 0 0 -14.000 40.415 L -46.622 59.249 A 28.0 28.0 0 0 1 -74.622 10.751 L -42.000 -8.083 A 28.0 28.0 0 0 0 -28.000 -32.332 L -28.000 -70.000 A 28.0 28.0 0 0 1 28.000 -70.000 L 28.000 -32.332 A 28.0 28.0 0 0 0 42.000 -8.083 Z";

pub const SIDEBAR: Icon = Icon { stroke: "M5.7,4.5 H18.3 A3.2,3.2 0 0 1 21.5,7.7 V16.3 A3.2,3.2 0 0 1 18.3,19.5 H5.7 A3.2,3.2 0 0 1 2.5,16.3 V7.7 A3.2,3.2 0 0 1 5.7,4.5 Z M9.2,4.8 V19.2", fill: "", mirror: false, weight: 2.1 };
pub const PLAY: Icon = Icon { stroke: "", fill: "M7.5,5.3 C7.5,4.1 8.8,3.4 9.8,4 L19.3,10.3 C20.3,10.9 20.3,12.4 19.3,13 L9.8,19.6 C8.8,20.3 7.5,19.6 7.5,18.4 Z", mirror: false, weight: 2.1 };
pub const PAUSE: Icon = Icon { stroke: "", fill: "M6,4 H9 A1.75,1.75 0 0 1 10.75,5.75 V18.25 A1.75,1.75 0 0 1 9,20 H6 A1.75,1.75 0 0 1 4.25,18.25 V5.75 A1.75,1.75 0 0 1 6,4 Z M15,4 H18 A1.75,1.75 0 0 1 19.75,5.75 V18.25 A1.75,1.75 0 0 1 18,20 H15 A1.75,1.75 0 0 1 13.25,18.25 V5.75 A1.75,1.75 0 0 1 15,4 Z", mirror: false, weight: 2.1 };
pub const NEXT: Icon = Icon { stroke: "", fill: "M4.5,6.6 C4.5,5.4 5.8,4.8 6.8,5.4 L15.2,10.8 C16.1,11.4 16.1,12.6 15.2,13.2 L6.8,18.6 C5.8,19.2 4.5,18.6 4.5,17.4 Z M17.8,5.5 A1.35,1.35 0 0 1 20.5,5.5 V18.5 A1.35,1.35 0 0 1 17.8,18.5 Z", mirror: false, weight: 2.1 };
pub const PREVIOUS: Icon = Icon { stroke: "", fill: "M4.5,6.6 C4.5,5.4 5.8,4.8 6.8,5.4 L15.2,10.8 C16.1,11.4 16.1,12.6 15.2,13.2 L6.8,18.6 C5.8,19.2 4.5,18.6 4.5,17.4 Z M17.8,5.5 A1.35,1.35 0 0 1 20.5,5.5 V18.5 A1.35,1.35 0 0 1 17.8,18.5 Z", mirror: true, weight: 2.1 };
pub const SHUFFLE: Icon = Icon { stroke: "M3.5,7 H6.5 C9,7 10.2,8.6 12,12 C13.8,15.4 15,17 17.5,17 H20 M3.5,17 H6.5 C8.2,17 9.3,16.2 10.4,14.6 M13.6,9.4 C14.7,7.8 15.8,7 17.5,7 H20 M17.5,4.5 L20,7 L17.5,9.5 M17.5,14.5 L20,17 L17.5,19.5", fill: "", mirror: false, weight: 2.1 };
pub const REPEAT: Icon = Icon { stroke: "M4,12 V10 A4,4 0 0 1 8,6 H19 M16.5,3.5 L19,6 L16.5,8.5 M20,12 V14 A4,4 0 0 1 16,18 H5 M7.5,20.5 L5,18 L7.5,15.5", fill: "", mirror: false, weight: 2.1 };
pub const REPEAT_ONE: Icon = Icon { stroke: "M4,12 V10 A4,4 0 0 1 8,6 H19 M16.5,3.5 L19,6 L16.5,8.5 M20,12 V14 A4,4 0 0 1 16,18 H5 M7.5,20.5 L5,18 L7.5,15.5 M11,10.6 L12.4,9.7 V14.3", fill: "", mirror: false, weight: 2.1 };
pub const HEART: Icon = Icon { stroke: "M12,20 C12,20 3.4,15.2 3.4,9.3 A4.6,4.6 0 0 1 12,7.4 A4.6,4.6 0 0 1 20.6,9.3 C20.6,15.2 12,20 12,20 Z", fill: "", mirror: false, weight: 2.1 };
pub const HEART_FULL: Icon = Icon { stroke: "", fill: "M12,20 C12,20 3.4,15.2 3.4,9.3 A4.6,4.6 0 0 1 12,7.4 A4.6,4.6 0 0 1 20.6,9.3 C20.6,15.2 12,20 12,20 Z", mirror: false, weight: 2.1 };
pub const LYRICS: Icon = Icon { stroke: "M6,4.5 H18 A2.5,2.5 0 0 1 20.5,7 V14.5 A2.5,2.5 0 0 1 18,17 H12.5 L8,20.5 V17 H6 A2.5,2.5 0 0 1 3.5,14.5 V7 A2.5,2.5 0 0 1 6,4.5 Z M8,9 H16 M8,12.5 H13", fill: "", mirror: false, weight: 2.1 };
pub const QUEUE: Icon = Icon { stroke: "M4,6 H17 M4,11.5 H17 M4,17 H11", fill: "M14.5,14.4 C14.5,13.6 15.3,13.2 16,13.6 L20.4,16.3 C21,16.7 21,17.5 20.4,17.9 L16,20.6 C15.3,21 14.5,20.6 14.5,19.8 Z", mirror: false, weight: 2.1 };
pub const VOLUME: Icon = Icon { stroke: "M16.5,9 A4,4 0 0 1 16.5,15 M19.2,6.3 A7.6,7.6 0 0 1 19.2,17.7", fill: "M3.5,10 A1.5,1.5 0 0 1 5,8.5 H7.6 L11.4,5.2 C12.1,4.6 13.2,5.1 13.2,6 V18 C13.2,18.9 12.1,19.4 11.4,18.8 L7.6,15.5 H5 A1.5,1.5 0 0 1 3.5,14 Z", mirror: false, weight: 2.1 };
pub const MORE: Icon = Icon { stroke: "", fill: "M3.2,12 A2.1,2.1 0 1 0 7.4,12 A2.1,2.1 0 1 0 3.2,12 Z M9.9,12 A2.1,2.1 0 1 0 14.1,12 A2.1,2.1 0 1 0 9.9,12 Z M16.6,12 A2.1,2.1 0 1 0 20.8,12 A2.1,2.1 0 1 0 16.6,12 Z", mirror: false, weight: 2.1 };
pub const ADD: Icon = Icon { stroke: "M12,5 V19 M5,12 H19", fill: "", mirror: false, weight: 2.1 };
pub const CHECK: Icon = Icon { stroke: "M5,12.5 L10,17.5 L19.5,7", fill: "", mirror: false, weight: 2.1 };
pub const SEARCH: Icon = Icon { stroke: "M4,10.5 A6.5,6.5 0 1 0 17,10.5 A6.5,6.5 0 1 0 4,10.5 Z M15.6,15.6 L20,20", fill: "", mirror: false, weight: 2.1 };
pub const HOME: Icon = Icon { stroke: "M4,10.4 L12,4 L20,10.4 V18.5 A2,2 0 0 1 18,20.5 H15 V15.5 A1.5,1.5 0 0 0 13.5,14 H10.5 A1.5,1.5 0 0 0 9,15.5 V20.5 H6 A2,2 0 0 1 4,18.5 Z", fill: "", mirror: false, weight: 2.1 };
pub const LIBRARY: Icon = Icon { stroke: "M5,4.5 V19.5 M9.5,4.5 V19.5 M14,5.5 L18.5,19", fill: "", mirror: false, weight: 2.1 };
pub const GLOBE: Icon = Icon { stroke: "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z M3.8,12 H20.2 M12,3.5 C8.8,6.5 8.8,17.5 12,20.5 M12,3.5 C15.2,6.5 15.2,17.5 12,20.5", fill: "", mirror: false, weight: 1.9 };
pub const BACK: Icon = Icon { stroke: "M19.5,12 H5 M11,6 L5,12 L11,18", fill: "", mirror: false, weight: 2.1 };
pub const FULL_SCREEN: Icon = Icon { stroke: "M4,9 V6 A2,2 0 0 1 6,4 H9 M15,4 H18 A2,2 0 0 1 20,6 V9 M20,15 V18 A2,2 0 0 1 18,20 H15 M9,20 H6 A2,2 0 0 1 4,18 V15", fill: "", mirror: false, weight: 2.1 };
pub const CINEMA: Icon = Icon { stroke: "M5,5 H19 A2.5,2.5 0 0 1 21.5,7.5 V15.5 A2.5,2.5 0 0 1 19,18 H5 A2.5,2.5 0 0 1 2.5,15.5 V7.5 A2.5,2.5 0 0 1 5,5 Z M8.5,21 H15.5", fill: "M10,9.4 C10,8.8 10.6,8.4 11.2,8.8 L14.6,10.9 C15.1,11.2 15.1,11.8 14.6,12.1 L11.2,14.2 C10.6,14.6 10,14.2 10,13.6 Z", mirror: false, weight: 2.1 };
pub const DOWN: Icon = Icon { stroke: "M6,9 L12,15 L18,9", fill: "", mirror: false, weight: 2.1 };
pub const VOLUME_LOW: Icon = Icon { stroke: "M16.5,9 A4,4 0 0 1 16.5,15", fill: "M3.5,10 A1.5,1.5 0 0 1 5,8.5 H7.6 L11.4,5.2 C12.1,4.6 13.2,5.1 13.2,6 V18 C13.2,18.9 12.1,19.4 11.4,18.8 L7.6,15.5 H5 A1.5,1.5 0 0 1 3.5,14 Z", mirror: false, weight: 2.1 };
pub const LEAVE_FULL_SCREEN: Icon = Icon { stroke: "M9,4 V7 A2,2 0 0 1 7,9 H4 M15,4 V7 A2,2 0 0 0 17,9 H20 M20,15 H17 A2,2 0 0 0 15,17 V20 M4,15 H7 A2,2 0 0 1 9,17 V20", fill: "", mirror: false, weight: 2.1 };
pub const MUTED: Icon = Icon { stroke: "M16.2,9.4 L21,14.2 M21,9.4 L16.2,14.2", fill: "M3.5,10 A1.5,1.5 0 0 1 5,8.5 H7.6 L11.4,5.2 C12.1,4.6 13.2,5.1 13.2,6 V18 C13.2,18.9 12.1,19.4 11.4,18.8 L7.6,15.5 H5 A1.5,1.5 0 0 1 3.5,14 Z", mirror: false, weight: 2.1 };
pub const NOTE: Icon = Icon { stroke: "M9.5,17.5 V6 L19.5,4.2 V15.5", fill: "M4.2,17.6 A2.7,2.3 0 1 0 9.6,17.6 A2.7,2.3 0 1 0 4.2,17.6 Z M14.2,15.6 A2.7,2.3 0 1 0 19.6,15.6 A2.7,2.3 0 1 0 14.2,15.6 Z", mirror: false, weight: 2.1 };
pub const CLOCK: Icon = Icon { stroke: "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z M12,7.5 V12 L15,14", fill: "", mirror: false, weight: 2.1 };
pub const PIN: Icon = Icon { stroke: "M15,3.8 L20.2,9 L16.6,10.6 L13.2,14 L13.6,17.8 L12.3,19.1 L4.9,11.7 L6.2,10.4 L10,10.8 L13.4,7.4 Z M8.6,15.4 L4,20", fill: "", mirror: false, weight: 2.1 };
pub const GRID: Icon = Icon { stroke: "", fill: "M6,4 H9 A2,2 0 0 1 11,6 V9 A2,2 0 0 1 9,11 H6 A2,2 0 0 1 4,9 V6 A2,2 0 0 1 6,4 Z M15,4 H18 A2,2 0 0 1 20,6 V9 A2,2 0 0 1 18,11 H15 A2,2 0 0 1 13,9 V6 A2,2 0 0 1 15,4 Z M6,13 H9 A2,2 0 0 1 11,15 V18 A2,2 0 0 1 9,20 H6 A2,2 0 0 1 4,18 V15 A2,2 0 0 1 6,13 Z M15,13 H18 A2,2 0 0 1 20,15 V18 A2,2 0 0 1 18,20 H15 A2,2 0 0 1 13,18 V15 A2,2 0 0 1 15,13 Z", mirror: false, weight: 2.1 };
pub const LIST: Icon = Icon { stroke: "M9,6 H20 M9,12 H20 M9,18 H20", fill: "M3.5,6 A1.4,1.4 0 1 0 6.3,6 A1.4,1.4 0 1 0 3.5,6 Z M3.5,12 A1.4,1.4 0 1 0 6.3,12 A1.4,1.4 0 1 0 3.5,12 Z M3.5,18 A1.4,1.4 0 1 0 6.3,18 A1.4,1.4 0 1 0 3.5,18 Z", mirror: false, weight: 2.1 };
pub const LINK: Icon = Icon { stroke: "M10,14 L14,10 M8.5,11.5 L6.8,13.2 A3.5,3.5 0 0 0 11.8,18.2 L13.5,16.5 M15.5,12.5 L17.2,10.8 A3.5,3.5 0 0 0 12.2,5.8 L10.5,7.5", fill: "", mirror: false, weight: 2.1 };
pub const EQUALIZER: Icon = Icon { stroke: "M6,4 V20 M12,4 V20 M18,4 V20", fill: "M3.4,9 A2.6,2.6 0 1 0 8.6,9 A2.6,2.6 0 1 0 3.4,9 Z M9.4,15 A2.6,2.6 0 1 0 14.6,15 A2.6,2.6 0 1 0 9.4,15 Z M15.4,8 A2.6,2.6 0 1 0 20.6,8 A2.6,2.6 0 1 0 15.4,8 Z", mirror: false, weight: 2.1 };
pub const KEYBOARD: Icon = Icon { stroke: "M4.7,6 H19.3 A2.2,2.2 0 0 1 21.5,8.2 V15.8 A2.2,2.2 0 0 1 19.3,18 H4.7 A2.2,2.2 0 0 1 2.5,15.8 V8.2 A2.2,2.2 0 0 1 4.7,6 Z M8.5,14.5 H15.5", fill: "M5.6,10 A1.15,1.15 0 1 0 7.9,10 A1.15,1.15 0 1 0 5.6,10 Z M9,10 A1.15,1.15 0 1 0 11.3,10 A1.15,1.15 0 1 0 9,10 Z M12.6,10 A1.15,1.15 0 1 0 14.9,10 A1.15,1.15 0 1 0 12.6,10 Z M16.1,10 A1.15,1.15 0 1 0 18.4,10 A1.15,1.15 0 1 0 16.1,10 Z", mirror: false, weight: 1.9 };
pub const PALETTE: Icon = Icon { stroke: "M12,3.5 A8.5,8.5 0 1 0 12,20.5 C13.7,20.5 14.1,19.3 13.5,18.1 C12.9,16.8 13.7,15.5 15.3,15.5 H17.4 C19.3,15.5 20.5,14.1 20.5,12 C20.5,7.2 16.7,3.5 12,3.5 Z", fill: "M6.5,11.6 A1.3,1.3 0 1 0 9.1,11.6 A1.3,1.3 0 1 0 6.5,11.6 Z M9,7.8 A1.3,1.3 0 1 0 11.6,7.8 A1.3,1.3 0 1 0 9,7.8 Z M13.4,8 A1.3,1.3 0 1 0 16,8 A1.3,1.3 0 1 0 13.4,8 Z", mirror: false, weight: 2.1 };
pub const PICTURE: Icon = Icon { stroke: "M6,4.5 H18 A2.5,2.5 0 0 1 20.5,7 V17 A2.5,2.5 0 0 1 18,19.5 H6 A2.5,2.5 0 0 1 3.5,17 V7 A2.5,2.5 0 0 1 6,4.5 Z M4,16.5 L8.8,12 L13,16 L15.6,13.6 L20,17.5", fill: "M13.6,8.9 A1.5,1.5 0 1 0 16.6,8.9 A1.5,1.5 0 1 0 13.6,8.9 Z", mirror: false, weight: 2.1 };
pub const MOON: Icon = Icon { stroke: "", fill: "M20.3,14.6 A8.8,8.8 0 1 1 9.4,3.7 C10.1,3.5 10.7,4.2 10.3,4.9 A6.6,6.6 0 0 0 19.1,13.7 C19.8,13.3 20.5,13.9 20.3,14.6 Z", mirror: false, weight: 2.1 };
pub const FOLDER: Icon = Icon { stroke: "M3.5,7.2 A2.2,2.2 0 0 1 5.7,5 H9.3 L11.6,7.6 H18.3 A2.2,2.2 0 0 1 20.5,9.8 V16.8 A2.2,2.2 0 0 1 18.3,19 H5.7 A2.2,2.2 0 0 1 3.5,16.8 Z", fill: "", mirror: false, weight: 2.1 };
pub const SETTINGS: Icon = Icon { stroke: "M10.21,5.54 L10.48,3.13 L13.52,3.13 L13.79,5.54 L15.30,6.17 L17.20,4.65 L19.35,6.80 L17.83,8.70 L18.46,10.21 L20.87,10.48 L20.87,13.52 L18.46,13.79 L17.83,15.30 L19.35,17.20 L17.20,19.35 L15.30,17.83 L13.79,18.46 L13.52,20.87 L10.48,20.87 L10.21,18.46 L8.70,17.83 L6.80,19.35 L4.65,17.20 L6.17,15.30 L5.54,13.79 L3.13,13.52 L3.13,10.48 L5.54,10.21 L6.17,8.70 L4.65,6.80 L6.80,4.65 L8.70,6.17 Z M9.2,12 A2.8,2.8 0 1 0 14.8,12 A2.8,2.8 0 1 0 9.2,12 Z", fill: "", mirror: false, weight: 1.9 };
pub const FORWARD: Icon = Icon { stroke: "M4.5,12 H19 M13,6 L19,12 L13,18", fill: "", mirror: false, weight: 2.1 };
pub const SORT: Icon = Icon { stroke: "M8,5 V19 M4.5,8.5 L8,5 L11.5,8.5 M16,19 V5 M12.5,15.5 L16,19 L19.5,15.5", fill: "", mirror: false, weight: 2.1 };
pub const REMOVE: Icon = Icon { stroke: "M5,7 H19 M10,7 V5.5 A1.5,1.5 0 0 1 11.5,4 H12.5 A1.5,1.5 0 0 1 14,5.5 V7 M7,7 L7.7,18 A2,2 0 0 0 9.7,20 H14.3 A2,2 0 0 0 16.3,18 L17,7", fill: "", mirror: false, weight: 2.1 };
pub const UNDO: Icon = Icon { stroke: "M8.5,5 L4.5,9 L8.5,13 M4.5,9 H14 A5.25,5.25 0 0 1 14,19.5 H9", fill: "", mirror: false, weight: 2.1 };
pub const OPEN: Icon = Icon { stroke: "M10,5 H7 A2.5,2.5 0 0 0 4.5,7.5 V17 A2.5,2.5 0 0 0 7,19.5 H16.5 A2.5,2.5 0 0 0 19,17 V14 M14,4.5 H19.5 V10 M19,5 L11.5,12.5", fill: "", mirror: false, weight: 2.1 };
pub const EDIT: Icon = Icon { stroke: "M4.5,19.5 L5.5,15.5 L15.5,5.5 A2.1,2.1 0 0 1 18.5,8.5 L8.5,18.5 Z", fill: "", mirror: false, weight: 2.1 };
pub const RIGHT: Icon = Icon { stroke: "M9.2,5.8 L15.4,12 L9.2,18.2", fill: "", mirror: false, weight: 2.1 };
pub const LEFT: Icon = Icon { stroke: "M9.2,5.8 L15.4,12 L9.2,18.2", fill: "", mirror: true, weight: 2.1 };
pub const SPARK: Icon = Icon { stroke: "M11,4.2 C11.6,9.3 14.1,11.8 19.2,12.4 C14.1,13 11.6,15.5 11,20.6 C10.4,15.5 7.9,13 2.8,12.4 C7.9,11.8 10.4,9.3 11,4.2 Z", fill: "M18.6,2.6 C18.9,4.8 19.9,5.8 22.1,6.1 C19.9,6.4 18.9,7.4 18.6,9.6 C18.3,7.4 17.3,6.4 15.1,6.1 C17.3,5.8 18.3,4.8 18.6,2.6 Z", mirror: false, weight: 1.9 };
pub const NOT_INTERESTED: Icon = Icon { stroke: "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z M6.2,6.2 L17.8,17.8", fill: "", mirror: false, weight: 2.1 };
pub const AGAIN: Icon = Icon { stroke: "M19,12 A7,7 0 1 1 16.4,6.6 M16.8,2.9 V6.9 H12.8", fill: "", mirror: false, weight: 2.1 };
pub const HISTORY: Icon = Icon { stroke: "M4.6,9.4 A8,8 0 1 1 4,12.6 M4.2,5 V9.6 H8.8 M12,8 V12.4 L15,14.2", fill: "", mirror: false, weight: 2.1 };
pub const BLANK: Icon = Icon { stroke: "", fill: "", mirror: false, weight: 2.0 };
pub const DOWNLOAD: Icon = Icon { stroke: "M12,3.5 V15 M7,10.5 L12,15.5 L17,10.5 M4.5,20 H19.5", fill: "", mirror: false, weight: 2.1 };
pub const STORAGE: Icon = Icon { stroke: "M4.5,6.4 A7.5,2.9 0 1 0 19.5,6.4 A7.5,2.9 0 1 0 4.5,6.4 Z M4.5,6.4 V17.6 A7.5,2.9 0 0 0 19.5,17.6 V6.4 M4.5,12 A7.5,2.9 0 0 0 19.5,12", fill: "", mirror: false, weight: 2.1 };
pub const ABOUT: Icon = Icon { stroke: "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z M12,11.3 V16", fill: "M10.6,7.9 A1.4,1.4 0 1 0 13.4,7.9 A1.4,1.4 0 1 0 10.6,7.9 Z", mirror: false, weight: 2.1 };
pub const HELP: Icon = Icon { stroke: "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z M9.5,9.7 A2.6,2.6 0 1 1 13.1,12.1 C12.3,12.5 12,12.9 12,13.7", fill: "M10.7,16.7 A1.3,1.3 0 1 0 13.3,16.7 A1.3,1.3 0 1 0 10.7,16.7 Z", mirror: false, weight: 2.1 };
pub const DOCS: Icon = Icon { stroke: "M7.7,3.5 H13.5 L18.5,8.5 V18.3 A2.2,2.2 0 0 1 16.3,20.5 H7.7 A2.2,2.2 0 0 1 5.5,18.3 V5.7 A2.2,2.2 0 0 1 7.7,3.5 Z M9,12.3 H15 M9,16 H13", fill: "", mirror: false, weight: 2.1 };
pub const ARTIST: Icon = Icon { stroke: "", fill: "M7.9,8 A4.1,4.1 0 1 0 16.1,8 A4.1,4.1 0 1 0 7.9,8 Z M12,13.8 C16.4,13.8 19.6,15.9 19.9,18.9 C20,19.8 19.3,20.5 18.4,20.5 H5.6 C4.7,20.5 4,19.8 4.1,18.9 C4.4,15.9 7.6,13.8 12,13.8 Z", mirror: false, weight: 2.1 };
pub const ALBUM: Icon = Icon { stroke: "M3.5,12 A8.5,8.5 0 1 0 20.5,12 A8.5,8.5 0 1 0 3.5,12 Z", fill: "M9.4,12 A2.6,2.6 0 1 0 14.6,12 A2.6,2.6 0 1 0 9.4,12 Z", mirror: false, weight: 2.1 };
pub const PLAYLIST: Icon = Icon { stroke: "M4,6 H15 M4,11 H12 M4,16 H9 M17,16.5 V7.5 L20.5,6.5", fill: "M12.2,17 A2.4,2.2 0 1 0 17,17 A2.4,2.2 0 1 0 12.2,17 Z", mirror: false, weight: 2.1 };
pub const DISCORD: Icon = Icon { stroke: "", fill: "M8.9,4.2 L9.6,5.6 C11.2,5.3 12.8,5.3 14.4,5.6 L15.1,4.2 C16.8,4.5 18.4,5 19.8,5.7 C22.3,9.5 23.2,13.5 22.8,17.6 C21,19 19.2,19.9 17.2,20.5 L15.9,18.4 C16.6,18.2 17.2,17.9 17.8,17.5 L17.4,17.2 C14,18.8 10,18.8 6.6,17.2 L6.2,17.5 C6.8,17.9 7.4,18.2 8.1,18.4 L6.8,20.5 C4.8,19.9 3,19 1.2,17.6 C0.8,13.5 1.7,9.5 4.2,5.7 C5.6,5 7.2,4.5 8.9,4.2 Z M6.1,12.7 A2.1,2.3 0 1 0 10.3,12.7 A2.1,2.3 0 1 0 6.1,12.7 Z M13.7,12.7 A2.1,2.3 0 1 0 17.9,12.7 A2.1,2.3 0 1 0 13.7,12.7 Z", mirror: false, weight: 2.1 };
pub const HEADPHONES: Icon = Icon { stroke: "M4.5,15.5 V12 A7.5,7.5 0 0 1 19.5,12 V15.5", fill: "M4.6,13.2 H6.4 A1.6,1.6 0 0 1 8,14.8 V18.2 A1.6,1.6 0 0 1 6.4,19.8 H6 A2.6,2.6 0 0 1 3.4,17.2 V14.4 A1.2,1.2 0 0 1 4.6,13.2 Z M17.6,13.2 H19.4 A1.2,1.2 0 0 1 20.6,14.4 V17.2 A2.6,2.6 0 0 1 18,19.8 H17.6 A1.6,1.6 0 0 1 16,18.2 V14.8 A1.6,1.6 0 0 1 17.6,13.2 Z", mirror: false, weight: 2.1 };
pub const SPEAKER: Icon = Icon { stroke: "M8,3.5 H16 A2.2,2.2 0 0 1 18.2,5.7 V18.3 A2.2,2.2 0 0 1 16,20.5 H8 A2.2,2.2 0 0 1 5.8,18.3 V5.7 A2.2,2.2 0 0 1 8,3.5 Z M9.2,14.4 A2.8,2.8 0 1 0 14.8,14.4 A2.8,2.8 0 1 0 9.2,14.4 Z", fill: "M10.7,7.6 A1.3,1.3 0 1 0 13.3,7.6 A1.3,1.3 0 1 0 10.7,7.6 Z", mirror: false, weight: 2.1 };
pub const SPEED: Icon = Icon { stroke: "M5.6,18 A8.5,8.5 0 1 1 18.4,18 M12,13.4 L15.6,9.2", fill: "M10.4,13.6 A1.6,1.6 0 1 0 13.6,13.6 A1.6,1.6 0 1 0 10.4,13.6 Z", mirror: false, weight: 2.1 };
pub const ECHO: Icon = Icon { stroke: "M8.2,9 A5,5 0 0 1 8.2,15 M12,6.4 A9.2,9.2 0 0 1 12,17.6 M15.8,3.8 A13.6,13.6 0 0 1 15.8,20.2", fill: "M3,12 A1.7,1.7 0 1 0 6.4,12 A1.7,1.7 0 1 0 3,12 Z", mirror: false, weight: 2.1 };
pub const SAME_LEVEL: Icon = Icon { stroke: "M4.5,10.5 V13.5 M8.25,10.5 V13.5 M12,10.5 V13.5 M15.75,10.5 V13.5 M19.5,10.5 V13.5 M4,5.5 H20 M4,18.5 H20", fill: "", mirror: false, weight: 2.1 };
pub const MINI: Icon = Icon { stroke: "M5,5 H19 A2.5,2.5 0 0 1 21.5,7.5 V16.5 A2.5,2.5 0 0 1 19,19 H5 A2.5,2.5 0 0 1 2.5,16.5 V7.5 A2.5,2.5 0 0 1 5,5 Z", fill: "M12.9,11.5 H17.4 A1.2,1.2 0 0 1 18.6,12.7 V15 A1.2,1.2 0 0 1 17.4,16.2 H12.9 A1.2,1.2 0 0 1 11.7,15 V12.7 A1.2,1.2 0 0 1 12.9,11.5 Z", mirror: false, weight: 2.1 };
pub const SHOW: Icon = Icon { stroke: "M2.8,12 C5.2,7.9 8.4,5.8 12,5.8 C15.6,5.8 18.8,7.9 21.2,12 C18.8,16.1 15.6,18.2 12,18.2 C8.4,18.2 5.2,16.1 2.8,12 Z", fill: "M9.1,12 A2.9,2.9 0 1 0 14.9,12 A2.9,2.9 0 1 0 9.1,12 Z", mirror: false, weight: 2.1 };
pub const OFFLINE: Icon = Icon { stroke: "M8.2,18 H7.2 A4.1,4.1 0 0 1 6.6,9.85 M9.6,6.6 A5.6,5.6 0 0 1 17.2,10.1 A3.9,3.9 0 0 1 19.6,16.6 M4.2,4.2 L19.8,19.8", fill: "", mirror: false, weight: 2.1 };
pub const NUMBERS: Icon = Icon { stroke: "M4.5,19.5 H19.5 M7,15.5 V11.5 M12,15.5 V5.5 M17,15.5 V9", fill: "", mirror: false, weight: 2.1 };
pub const BELL: Icon = Icon { stroke: "M12,3.8 A5.8,5.8 0 0 1 17.8,9.6 V13.2 L19.4,16.2 A0.9,0.9 0 0 1 18.6,17.5 H5.4 A0.9,0.9 0 0 1 4.6,16.2 L6.2,13.2 V9.6 A5.8,5.8 0 0 1 12,3.8 Z M10,20.4 A2.4,2.4 0 0 0 14,20.4", fill: "", mirror: false, weight: 2.1 };
pub const BELL_ON: Icon = Icon { stroke: "M12,3.8 A5.8,5.8 0 0 1 17.8,9.6 V13.2 L19.4,16.2 A0.9,0.9 0 0 1 18.6,17.5 H5.4 A0.9,0.9 0 0 1 4.6,16.2 L6.2,13.2 V9.6 A5.8,5.8 0 0 1 12,3.8 Z M10,20.4 A2.4,2.4 0 0 0 14,20.4", fill: "M12,3.8 A5.8,5.8 0 0 1 17.8,9.6 V13.2 L19.4,16.2 A0.9,0.9 0 0 1 18.6,17.5 H5.4 A0.9,0.9 0 0 1 4.6,16.2 L6.2,13.2 V9.6 A5.8,5.8 0 0 1 12,3.8 Z", mirror: false, weight: 2.1 };
pub const SUN: Icon = Icon { stroke: "M7.8,12 A4.2,4.2 0 1 0 16.2,12 A4.2,4.2 0 1 0 7.8,12 Z M12,3 V4.6 M12,19.4 V21 M3,12 H4.6 M19.4,12 H21 M5.6,5.6 L6.7,6.7 M17.3,17.3 L18.4,18.4 M18.4,5.6 L17.3,6.7 M6.7,17.3 L5.6,18.4", fill: "", mirror: false, weight: 2.1 };
pub const MINIMIZE: Icon = Icon { stroke: "M6,12 H18", fill: "", mirror: false, weight: 2.1 };
pub const MAXIMIZE: Icon = Icon { stroke: "M7.5,6 H16.5 A1.5,1.5 0 0 1 18,7.5 V16.5 A1.5,1.5 0 0 1 16.5,18 H7.5 A1.5,1.5 0 0 1 6,16.5 V7.5 A1.5,1.5 0 0 1 7.5,6 Z", fill: "", mirror: false, weight: 2.1 };
pub const RESTORE: Icon = Icon { stroke: "M7,9 H14 A1.5,1.5 0 0 1 15.5,10.5 V17.5 A1.5,1.5 0 0 1 14,19 H7 A1.5,1.5 0 0 1 5.5,17.5 V10.5 A1.5,1.5 0 0 1 7,9 Z M9,6 H17 A1.5,1.5 0 0 1 18.5,7.5 V15", fill: "", mirror: false, weight: 2.1 };
pub const CLOSE: Icon = Icon { stroke: "M6.5,6.5 L17.5,17.5 M17.5,6.5 L6.5,17.5", fill: "", mirror: false, weight: 2.1 };

/// Smart shuffle's spark.
pub const SPARKLE: Icon = Icon { stroke: "", fill: "M12,0 C13.2,7.8 16.2,10.8 24,12 C16.2,13.2 13.2,16.2 12,24 C10.8,16.2 7.8,13.2 0,12 C7.8,10.8 10.8,7.8 12,0 Z", mirror: false, weight: 1.0 };
/// Home's round arrow: in a box of 16, drawn one and a half times as big.
pub const ROUND: Icon = Icon { stroke: "M18.8,13.9 A7.1,7.1 0 1 1 16.6,6.6", fill: "M20.8,8.9 L19.3,3.4 L14.2,7.5 Z", mirror: false, weight: 2.8 };

// These are letters of Windows' own icon font.
pub const TRANSLATE: Icon = Icon { stroke: "", fill: "#F2B7", mirror: false, weight: 1.0 };
pub const TEXT_SIZE: Icon = Icon { stroke: "", fill: "#E8E9", mirror: false, weight: 1.0 };
pub const LETTERS: Icon = Icon { stroke: "", fill: "#E8D2", mirror: false, weight: 1.0 };
pub const MOUSE: Icon = Icon { stroke: "", fill: "#E962", mirror: false, weight: 1.0 };
pub const LAYERS: Icon = Icon { stroke: "", fill: "#E81E", mirror: false, weight: 1.0 };
pub const DOTS: Icon = Icon { stroke: "", fill: "#E80A", mirror: false, weight: 1.0 };
pub const BOLT: Icon = Icon { stroke: "", fill: "#E945", mirror: false, weight: 1.0 };
pub const CHECKS: Icon = Icon { stroke: "", fill: "#E9D5", mirror: false, weight: 1.0 };
pub const TASKBAR: Icon = Icon { stroke: "M5,5 H19 A2.5,2.5 0 0 1 21.5,7.5 V16.5 A2.5,2.5 0 0 1 19,19 H5 A2.5,2.5 0 0 1 2.5,16.5 V7.5 A2.5,2.5 0 0 1 5,5 Z M2.8,15 H21.2", fill: "M9.6,16.1 H14.4 V18 H9.6 Z", mirror: false, weight: 2.1 };
pub const TUNE: Icon = Icon { stroke: "", fill: "#E8D6", mirror: false, weight: 1.0 };
