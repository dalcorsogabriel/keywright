//! The app and tray icon, drawn in code at any size: a blue keycap with a
//! white K (Keywright). Grey when paused. Drawing it ourselves keeps it
//! sharp at every DPI, and the build turns the same drawing into the exe's
//! icon.

type Rgb = (u8, u8, u8);

/// Top of the key and its side, as (r, g, b).
pub const KEY: (Rgb, Rgb) = ((0x2F, 0x66, 0xEE), (0x1B, 0x3F, 0xA3));
pub const PAUSED: (Rgb, Rgb) = ((0x7D, 0x84, 0x90), (0x55, 0x5B, 0x66));

/// Distance from (x, y) to the segment a–b.
fn seg_dist(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((x - a.0) * dx + (y - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (px, py) = (a.0 + t * dx, a.1 + t * dy);
    ((x - px).powi(2) + (y - py).powi(2)).sqrt()
}

/// Renders a `size`×`size` icon as premultiplied **BGRA**, top row first,
/// the layout Windows expects for a 32-bit icon.
pub fn render(size: u32, paused: bool) -> Vec<u8> {
    let s = size as f32;
    let (top_colour, side_colour) = if paused { PAUSED } else { KEY };
    let radius = (s * 0.24).max(2.0);
    // The key seen slightly from above: its side shows under the top.
    let face = s - (s * 0.13).round().max(1.0);
    // K geometry, in pixels: a stem and two arms meeting at the stem.
    let half = (s * 0.075).max(0.95); // half the stroke width
    let stem_x = s * 0.35;
    let (top, bottom) = (face * 0.21, face * 0.79);
    let middle = (top + bottom) / 2.0;
    let joint = (stem_x + half * 0.6, middle + s * 0.05);
    let upper_end = (s * 0.68, top + half * 0.7);
    let lower_start = (stem_x + s * 0.13, middle - s * 0.02);
    let lower_end = (s * 0.70, bottom - half * 0.7);

    let rounded = |x: f32, y: f32, height: f32| -> bool {
        let cx = x.clamp(radius, s - radius);
        let cy = y.clamp(radius, height - radius);
        (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
    };
    let letter = |x: f32, y: f32| -> bool {
        let stem = (stem_x - half..stem_x + half).contains(&x) && (top..bottom).contains(&y);
        stem || seg_dist(x, y, joint, upper_end) <= half
            || seg_dist(x, y, lower_start, lower_end) <= half
    };

    const N: u32 = 4; // 4×4 supersampling for smooth edges
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut side, mut face_n, mut k) = (0u32, 0u32, 0u32);
            for sy in 0..N {
                for sx in 0..N {
                    let x = px as f32 + (sx as f32 + 0.5) / N as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / N as f32;
                    if !rounded(x, y, s) {
                        continue;
                    }
                    if !rounded(x, y, face) {
                        side += 1;
                    } else if letter(x, y) {
                        k += 1;
                    } else {
                        face_n += 1;
                    }
                }
            }
            let total = N * N;
            // Each part weighted by coverage: already premultiplied.
            let mix = |face_c: u8, side_c: u8| -> u8 {
                ((u32::from(face_c) * face_n + u32::from(side_c) * side + 255 * k) / total) as u8
            };
            let alpha = (side + face_n + k) * 255 / total;
            out.extend_from_slice(&[
                mix(top_colour.2, side_colour.2),
                mix(top_colour.1, side_colour.1),
                mix(top_colour.0, side_colour.0),
                alpha as u8,
            ]);
        }
    }
    out
}

/// An `.ico` file with the icon at the usual Windows sizes (32-bit DIBs).
pub fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| dib(s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, img) in sizes.iter().zip(&images) {
        let b = if *s >= 256 { 0 } else { *s as u8 };
        out.extend_from_slice(&[b, b, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend(img);
    }
    out
}

/// One icon image as stored in .ico files and icon resources: a
/// BITMAPINFOHEADER (double height), bottom-up BGRA, then the AND mask.
pub fn dib(size: u32) -> Vec<u8> {
    let px = render(size, false);
    let mut v = Vec::new();
    v.extend_from_slice(&40u32.to_le_bytes());
    v.extend_from_slice(&(size as i32).to_le_bytes());
    v.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(&(size * size * 4).to_le_bytes());
    v.extend_from_slice(&[0u8; 16]);
    for y in (0..size).rev() {
        let row = &px[(y * size * 4) as usize..((y + 1) * size * 4) as usize];
        // Icons store straight (not premultiplied) alpha.
        for p in row.chunks(4) {
            let a = u32::from(p[3]);
            let un = |c: u8| {
                (u32::from(c) * 255 + a / 2)
                    .checked_div(a)
                    .unwrap_or(0)
                    .min(255) as u8
            };
            v.extend_from_slice(&[un(p[0]), un(p[1]), un(p[2]), p[3]]);
        }
    }
    let mask_row = size.div_ceil(32) * 4;
    v.extend(std::iter::repeat_n(0u8, (mask_row * size) as usize));
    v
}

/// The compiled-resource (.res) file the linker embeds: the icon group as
/// resource 1 (Windows and GPUI use it for the exe, taskbar and title bar).
///
/// Also the version block, which gives the program its name in Task Manager,
/// in "Startup apps" and in the file's properties.
pub fn res_file(sizes: &[u32], version: &str) -> Vec<u8> {
    fn header(out: &mut Vec<u8>, data_len: u32, kind: u16, name: u16, flags: u16) {
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(&32u32.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&name.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // data version
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&0x0409u16.to_le_bytes()); // language
        out.extend_from_slice(&0u32.to_le_bytes()); // version
        out.extend_from_slice(&0u32.to_le_bytes()); // characteristics
    }
    fn pad(out: &mut Vec<u8>) {
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    let mut out = Vec::new();
    header(&mut out, 0, 0, 0, 0); // the empty first entry every .res has
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    for (i, s) in sizes.iter().enumerate() {
        let img = dib(*s);
        let id = (i + 1) as u16;
        header(&mut out, img.len() as u32, 3, id, 0x1010); // RT_ICON
        out.extend_from_slice(&img);
        pad(&mut out);
        let b = if *s >= 256 { 0 } else { *s as u8 };
        group.extend_from_slice(&[b, b, 0, 0]);
        group.extend_from_slice(&1u16.to_le_bytes());
        group.extend_from_slice(&32u16.to_le_bytes());
        group.extend_from_slice(&(img.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    header(&mut out, group.len() as u32, 14, 1, 0x1030); // RT_GROUP_ICON 1
    out.extend_from_slice(&group);
    pad(&mut out);
    let info = version_info(version);
    header(&mut out, info.len() as u32, 16, 1, 0x0030); // RT_VERSION 1
    out.extend_from_slice(&info);
    pad(&mut out);
    out
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// One node of a version block: header, key, value and children, each
/// starting on a 4-byte boundary. `text` values are counted in characters.
fn version_node(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    fn pad(out: &mut Vec<u8>) {
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    let count = if text { value.len() / 2 } else { value.len() };
    let mut out = vec![0, 0];
    out.extend_from_slice(&(count as u16).to_le_bytes());
    out.extend_from_slice(&u16::from(text).to_le_bytes());
    out.extend_from_slice(&utf16(key));
    if !value.is_empty() {
        pad(&mut out);
        out.extend_from_slice(value);
    }
    for c in children {
        pad(&mut out);
        out.extend_from_slice(c);
    }
    let len = (out.len() as u16).to_le_bytes();
    out[..2].copy_from_slice(&len);
    out
}

/// `VS_VERSIONINFO` for a version such as `0.4.0`.
fn version_info(version: &str) -> Vec<u8> {
    let mut n = version
        .split(['.', '-', '+'])
        .map(|p| p.parse::<u16>().unwrap_or(0));
    let [a, b, c] = std::array::from_fn(|_| u32::from(n.next().unwrap_or(0)));
    let mut fixed = Vec::new();
    for v in [
        0xFEEF_04BD, // signature
        0x0001_0000, // structure version
        a << 16 | b,
        c << 16,
        a << 16 | b,
        c << 16,
        0x3F, // flags mask
        0,
        0x0004_0004, // Windows NT, 32-bit API
        1,           // application
        0,
        0,
        0,
    ] {
        fixed.extend_from_slice(&u32::to_le_bytes(v));
    }
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", "dalcorsogabriel"),
        ("FileDescription", "Keywright"),
        ("FileVersion", version),
        ("InternalName", "keywright"),
        ("LegalCopyright", "GPL-3.0-or-later"),
        ("OriginalFilename", "keywright.exe"),
        ("ProductName", "Keywright"),
        ("ProductVersion", version),
    ]
    .iter()
    .map(|(k, v)| version_node(k, &utf16(v), true, &[]))
    .collect();
    let table = version_node("040904B0", &[], true, &strings);
    let translation = version_node("Translation", &[0x09, 0x04, 0xB0, 0x04], false, &[]);
    version_node(
        "VS_VERSION_INFO",
        &fixed,
        false,
        &[
            version_node("StringFileInfo", &[], true, &[table]),
            version_node("VarFileInfo", &[], true, &[translation]),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(img: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }

    #[test]
    fn the_version_block_is_well_formed() {
        let v = version_info("0.4.0");
        assert_eq!(usize::from(u16::from_le_bytes([v[0], v[1]])), v.len());
        assert_eq!(u16::from_le_bytes([v[2], v[3]]), 52);
        // 6 bytes of header + 16 UTF-16 units = 38, so the value starts at 40.
        assert_eq!(v[40..44], 0xFEEF_04BDu32.to_le_bytes());
        assert_eq!(v[48..52], 4u32.to_le_bytes());
    }

    #[test]
    fn corners_are_transparent_and_the_k_is_white() {
        for size in [16, 20, 24, 32, 48] {
            let img = render(size, false);
            assert_eq!(img.len(), (size * size * 4) as usize);
            assert_eq!(px(&img, size, 0, 0)[3], 0, "corner at {size}");
            let (sx, c) = ((size as f32 * 0.35) as u32, (size as f32 * 0.42) as u32);
            assert_eq!(
                px(&img, size, sx, c),
                [255, 255, 255, 255],
                "K stem at {size}"
            );
            let bg = px(&img, size, size - 2, c);
            assert_eq!(bg[3], 255);
            assert_eq!((bg[2], bg[1], bg[0]), KEY.0, "top of the key at {size}");
            let side = px(&img, size, size / 2, size - 1);
            assert_eq!((side[2], side[1], side[0]), KEY.1, "side at {size}");
        }
    }

    #[test]
    fn paused_icon_is_grey() {
        let img = render(16, true);
        let bg = px(&img, 16, 14, 7);
        assert_eq!((bg[2], bg[1], bg[0]), PAUSED.0);
    }

    #[test]
    fn colour_channels_never_exceed_alpha_premultiplied() {
        let img = render(24, false);
        for p in img.chunks(4) {
            assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
        }
    }
}
