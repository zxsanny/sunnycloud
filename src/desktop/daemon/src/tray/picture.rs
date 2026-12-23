/// Side of the icon in pixels.
pub(super) const SIDE: u32 = 32;

const SUN: [u8; 3] = [0xF2, 0xB7, 0x05];
const CLOUD: [u8; 3] = [0x22, 0x57, 0xCC];
/// The beams of the sun that the cloud leaves free, from end to end.
const BEAMS: [[(f32, f32); 2]; 4] = [
    [(15.3, 6.3), (13.4, 4.4)],
    [(20.5, 4.1), (20.5, 1.5)],
    [(25.7, 6.3), (27.6, 4.4)],
    [(27.9, 11.5), (30.5, 11.5)],
];
/// Half the width of a beam; its ends are round.
const BEAM_RADIUS: f32 = 0.9;
/// Samples per pixel and direction, for smooth edges.
const FINE: u32 = 4;

/// The logo of the web app (`web/public/favicon.svg`), a sun behind a cloud, as RGBA.
pub(super) fn logo() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut sum = [0_u32; 3];
            let mut covered = 0;
            for sample in 0..FINE * FINE {
                let at = |pixel: u32, step: u32| pixel as f32 + (step as f32 + 0.5) / FINE as f32;
                if let Some(color) = color_at(at(x, sample % FINE), at(y, sample / FINE)) {
                    covered += 1;
                    for (sum, part) in sum.iter_mut().zip(color) {
                        *sum += u32::from(part);
                    }
                }
            }
            pixels.extend(sum.map(|sum| (sum / covered.max(1)) as u8));
            pixels.push((covered * 255 / (FINE * FINE)) as u8);
        }
    }
    pixels
}

fn color_at(x: f32, y: f32) -> Option<[u8; 3]> {
    let in_circle = |cx: f32, cy: f32, r: f32| (x - cx).powi(2) + (y - cy).powi(2) <= r * r;
    let is_cloud = in_circle(9.0, 20.0, 6.0)
        || in_circle(15.7, 17.0, 8.0)
        || in_circle(23.0, 20.8, 5.2)
        || ((9.0..=23.0).contains(&x) && (17.0..=26.0).contains(&y));
    if is_cloud && y <= 26.0 {
        Some(CLOUD)
    } else if in_circle(20.5, 11.5, 5.5) || BEAMS.iter().any(|beam| in_beam(x, y, beam)) {
        Some(SUN)
    } else {
        None
    }
}

fn in_beam(x: f32, y: f32, [(ax, ay), (bx, by)]: &[(f32, f32); 2]) -> bool {
    let (dx, dy) = (bx - ax, by - ay);
    let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (x - ax - along * dx).hypot(y - ay - along * dy) <= BEAM_RADIUS
}
