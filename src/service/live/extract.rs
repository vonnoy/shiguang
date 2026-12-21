//! Live Photo 字节级解析：Android Motion Photo 内嵌视频范围、Apple 内容标识 UUID 提取。

use std::collections::HashSet;

/// 读取文件头多少字节寻找 Motion Photo XMP 标记与长度元数据。
pub const HEAD_SCAN_BYTES: u64 = 1024 * 1024;
/// 从文件尾反查 ftyp 时读取的尾部大小。
pub const TAIL_SCAN_BYTES: u64 = 1024 * 1024;

fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    find_sub(hay, needle).is_some()
}

/// 解析 XML 属性值（支持单/双引号与无引号）：`name="123"`。
fn attr_u64(hay: &[u8], name: &[u8]) -> Option<u64> {
    let pos = find_sub(hay, name)?;
    let mut i = pos + name.len();
    while i < hay.len() && hay[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= hay.len() || hay[i] != b'=' {
        return None;
    }
    i += 1;
    while i < hay.len() && hay[i].is_ascii_whitespace() {
        i += 1;
    }
    let quote = if i < hay.len() && (hay[i] == b'"' || hay[i] == b'\'') {
        let q = hay[i];
        i += 1;
        Some(q)
    } else {
        None
    };
    let start = i;
    while i < hay.len() && hay[i].is_ascii_digit() {
        i += 1;
    }
    if i == start {
        return None;
    }
    if let Some(q) = quote
        && (i >= hay.len() || hay[i] != q)
    {
        return None;
    }
    std::str::from_utf8(&hay[start..i]).ok()?.parse().ok()
}

fn mp4_header_ok(bytes: &[u8], start: usize, end: usize) -> bool {
    if start + 8 > end || end > bytes.len() {
        return false;
    }
    matches!(
        &bytes[start + 4..start + 8],
        b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip" | b"uuid"
    )
}

#[cfg(test)]
fn validate_mp4_range(bytes: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let end = end.min(bytes.len());
    if start + 8 > end {
        return None;
    }
    if mp4_header_ok(bytes, start, end) {
        return Some((start, end));
    }
    // 少数厂商会在视频前塞一点填充/对齐字节：在起点后 512 字节内找 ftyp
    let search_end = (start + 512).min(end.saturating_sub(8));
    if start < search_end
        && let Some(rel) = find_sub(&bytes[start..search_end], b"ftyp")
        && rel >= 4
    {
        let cand = start + rel - 4;
        if mp4_header_ok(bytes, cand, end) {
            return Some((cand, end));
        }
    }
    None
}

fn find_sub_rev(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    (0..=hay.len() - needle.len())
        .rev()
        .find(|&i| &hay[i..i + needle.len()] == needle)
}

#[cfg(test)]
fn find_mp4_start_backwards(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut limit = bytes.len();
    while let Some(pos) = find_sub_rev(&bytes[..limit], b"ftyp") {
        if pos >= 4 {
            let cand = pos - 4;
            let box_size = u32::from_be_bytes([
                bytes[cand],
                bytes[cand + 1],
                bytes[cand + 2],
                bytes[cand + 3],
            ]) as usize;
            if box_size == 0 || (box_size >= 8 && cand + box_size <= bytes.len()) {
                return Some((cand, bytes.len()));
            }
        }
        if pos < 5 {
            break;
        }
        limit = pos + 3;
    }
    None
}

fn container_video_length(head: &[u8]) -> Option<u64> {
    // 优先按单个 <Container:Item ...> 元素解析，避免拿到 Primary 图片的 Length
    let needle = b"Container:Item";
    let mut from = 0usize;
    while let Some(rel) = find_sub(&head[from..], needle) {
        let start = from + rel;
        let end = head[start..]
            .iter()
            .position(|&b| b == b'>')
            .map(|p| (start + p + 1).min(head.len()))
            .unwrap_or(head.len());
        let elem = &head[start..end];
        let is_video = contains(elem, b"video/mp4")
            || contains(elem, b"video/quicktime")
            || contains(elem, b"MotionPhoto");
        if is_video && let Some(n) = attr_u64(elem, b"Item:Length") {
            return Some(n);
        }
        from = end.max(start + needle.len());
    }
    // 兜底：有些 XMP 把元素转义了，直接围绕 Item:Mime="video/..." 找邻近的 Item:Length
    for mime in [
        b"Item:Mime=\"video/".as_slice(),
        b"Item:Mime='video/".as_slice(),
    ] {
        if let Some(pos) = find_sub(head, mime) {
            let before = pos.saturating_sub(400);
            let after = (pos + 400).min(head.len());
            let elem = &head[before..after];
            if let Some(n) = attr_u64(elem, b"Item:Length") {
                return Some(n);
            }
        }
    }
    None
}

/// 从 JPEG 字节中找到 Android Motion Photo 内嵌 MP4 的范围 `(start, end)`。
/// 支持：`GCamera:MotionPhoto`/`GCamera:MicroVideo` + `MicroVideoOffset`、
/// `Container:Directory` 里 `Item:Length`、以及从文件尾反查 `ftyp`。
#[cfg(test)]
pub fn extract_embedded_video_range(bytes: &[u8]) -> Option<(usize, usize)> {
    if bytes.len() < 16 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let scan_len = bytes.len().min(1024 * 1024);
    let head = &bytes[..scan_len];
    let has_motion = contains(head, b"GCamera:MotionPhoto")
        || contains(head, b"GCamera:MicroVideo")
        || (contains(head, b"Container:Item")
            && (contains(head, b"video/mp4") || contains(head, b"video/quicktime")));
    if !has_motion {
        return None;
    }
    let len = bytes.len();

    if let Some(off) = attr_u64(head, b"MicroVideoOffset")
        && off > 0
        && off < len as u64
    {
        let start = len - off as usize;
        if let Some(range) = validate_mp4_range(bytes, start, len) {
            return Some(range);
        }
    }
    if let Some(video_len) = container_video_length(head)
        && video_len > 0
        && video_len <= len as u64
    {
        let start = len - video_len as usize;
        if let Some(range) = validate_mp4_range(bytes, start, len) {
            return Some(range);
        }
    }
    // 只有明确带 MotionPhoto 标记才做尾部 ftyp 兜底，避免误判普通 JPEG
    find_mp4_start_backwards(bytes)
}

/// 人类可读的 Motion Photo 标记：出现在文件头 XMP 里才可能是内嵌实况照片。
pub fn has_motion_markers(head: &[u8]) -> bool {
    contains(head, b"GCamera:MotionPhoto")
        || contains(head, b"GCamera:MicroVideo")
        || (contains(head, b"Container:Item")
            && (contains(head, b"video/mp4") || contains(head, b"video/quicktime")))
}

/// 根据文件头元数据给出内嵌视频的候选起点（字节偏移），按可信度排序。
/// `file_len` 是完整文件长度；候选起点都从文件尾往前推算（Android Motion Photo 视频总在末尾）。
pub fn candidate_video_starts(head: &[u8], file_len: u64) -> Vec<u64> {
    let mut starts = Vec::new();
    if let Some(off) = attr_u64(head, b"MicroVideoOffset")
        && off > 0
        && off < file_len
    {
        starts.push(file_len - off);
    }
    if let Some(video_len) = container_video_length(head)
        && video_len > 0
        && video_len <= file_len
    {
        let s = file_len - video_len;
        if !starts.contains(&s) {
            starts.push(s);
        }
    }
    starts
}

/// 在文件尾部字节里反查可能的 MP4 起点（全局偏移）。
/// `tail` 是文件从 `tail_start` 开始的尾部切片，`file_len` 为完整文件长度。
pub fn tail_video_start(tail: &[u8], tail_start: u64, file_len: u64) -> Option<u64> {
    let mut limit = tail.len();
    while let Some(pos) = find_sub_rev(&tail[..limit], b"ftyp") {
        if pos >= 4 {
            let cand = pos - 4;
            let box_size =
                u32::from_be_bytes([tail[cand], tail[cand + 1], tail[cand + 2], tail[cand + 3]])
                    as usize;
            let global_start = tail_start + cand as u64;
            if box_size == 0 || (box_size >= 8 && global_start + box_size as u64 <= file_len) {
                return Some(global_start);
            }
        }
        if pos < 5 {
            break;
        }
        limit = pos + 3;
    }
    None
}

/// 用起点处读到的探测字节（至少 8 字节，通常 520 字节）校验 MP4 头，兼容起始填充。
/// 返回修正后的全局起点。
pub fn validate_video_probe(probe: &[u8], start: u64) -> Option<u64> {
    if probe.len() < 8 {
        return None;
    }
    if mp4_header_ok(probe, 0, probe.len()) {
        return Some(start);
    }
    let search_end = (512).min(probe.len().saturating_sub(8));
    if search_end > 0
        && let Some(rel) = find_sub(&probe[..search_end + 4], b"ftyp")
        && rel >= 4
    {
        let cand = rel - 4;
        if mp4_header_ok(probe, cand, probe.len()) {
            return Some(start + cand as u64);
        }
    }
    None
}

fn uuid_at(bytes: &[u8], i: usize) -> bool {
    const HYPHENS: [usize; 4] = [8, 13, 18, 23];
    if i + 36 > bytes.len() {
        return false;
    }
    for off in 0..36 {
        let b = bytes[i + off];
        if HYPHENS.contains(&off) {
            if b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    // 避免命中更长十六进制串里的子串
    !(i > 0 && bytes[i - 1].is_ascii_hexdigit())
}

/// 提取字节流中所有大写/小写 UUID 文本（转小写、去重），用于 Apple Live Photo 内容标识匹配。
pub fn extract_uuids(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    if bytes.len() < 36 {
        return out;
    }
    let mut seen = HashSet::new();
    let mut i = 0usize;
    while i + 36 <= bytes.len() {
        if uuid_at(bytes, i) {
            if let Ok(s) = std::str::from_utf8(&bytes[i..i + 36]) {
                let lower = s.to_ascii_lowercase();
                if seen.insert(lower.clone()) {
                    out.push(lower);
                }
            }
            i += 36;
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_mp4(n: usize) -> Vec<u8> {
        let mut v = vec![0u8; n.max(16)];
        let sz = v.len() as u32;
        v[0..4].copy_from_slice(&sz.to_be_bytes());
        v[4..8].copy_from_slice(b"ftyp");
        v[8..12].copy_from_slice(b"isom");
        v[12..16].copy_from_slice(&0u32.to_be_bytes());
        for (i, b) in v.iter_mut().enumerate().skip(16) {
            *b = (i % 251) as u8;
        }
        v
    }

    fn fake_jpeg(xmp: &str, video: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(xmp.as_bytes());
        out.extend_from_slice(&[0xFF, 0xD9]);
        out.extend_from_slice(video);
        out
    }

    #[test]
    fn extracts_microvideo_offset() {
        let video = fake_mp4(120);
        let xmp = format!(
            "GCamera:MicroVideo=\"1\" GCamera:MicroVideoOffset=\"{}\"",
            video.len()
        );
        let jpeg = fake_jpeg(&xmp, &video);
        let start = jpeg.len() - video.len();
        assert_eq!(
            extract_embedded_video_range(&jpeg),
            Some((start, jpeg.len()))
        );
    }

    #[test]
    fn extracts_container_directory_motion_photo() {
        let video = fake_mp4(160);
        let xmp = format!(
            "<rdf:Description GCamera:MotionPhoto='1' Container:Directory='x'>\
             <Container:Item Item:Mime='image/jpeg' Item:Length='40'/>\
             <Container:Item Item:Semantic='MotionPhoto' Item:Mime='video/mp4' Item:Length='{}' Item:Padding='0'/>\
             </rdf:Description>",
            video.len()
        );
        let jpeg = fake_jpeg(&xmp, &video);
        let start = jpeg.len() - video.len();
        assert_eq!(
            extract_embedded_video_range(&jpeg),
            Some((start, jpeg.len()))
        );
    }

    #[test]
    fn normal_jpeg_has_no_embedded_video() {
        let jpeg = fake_jpeg("just some exif", &fake_mp4(100));
        assert_eq!(extract_embedded_video_range(&jpeg), None);
        assert_eq!(extract_embedded_video_range(b"not a jpeg"), None);
    }

    #[test]
    fn extracts_uuids_from_both_cases() {
        let data = b"junk 756B13AE-4C24-4E9E-BB8C-2059FD38B639 and 756b13ae-4c24-4e9e-bb8c-2059fd38b639 tail";
        let ids = extract_uuids(data);
        assert_eq!(ids, vec!["756b13ae-4c24-4e9e-bb8c-2059fd38b639"]);
    }

    #[test]
    fn streaming_helpers_find_tail_start_and_validate_probe() {
        let video = fake_mp4(200);
        let mut file = vec![0xFFu8; 300];
        file.extend_from_slice(&video);
        let tail_start = 300u64;
        let start = tail_video_start(&file[300..], tail_start, file.len() as u64);
        assert_eq!(start, Some(300));
        let probe = &file[300..320];
        assert_eq!(validate_video_probe(probe, 300), Some(300));
        // 起点前有 4 字节填充时仍可修正
        let mut padded = vec![0u8; 4];
        padded.extend_from_slice(&video);
        assert_eq!(validate_video_probe(&padded, 100), Some(104));
        assert!(has_motion_markers(b"GCamera:MotionPhoto=1"));
        assert!(!has_motion_markers(b"hello"));
    }
}
