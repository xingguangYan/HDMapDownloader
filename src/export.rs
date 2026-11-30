//! 导出：把已下载的瓦片打包为 ZIP，并在资源管理器中打开
//! v4.3: 合并大图（PNG/JPEG）与 GeoTIFF(带地理参考, EPSG:4326)
use image::GenericImage;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

/// 把 cache_root/tiles/<layer>/z/x/y.png 按网格合并为一张 RGB 大图
pub fn merge_tiles(
    cache_root: &Path,
    layer: &str,
    z: u8,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
) -> Result<image::RgbImage, String> {
    let w = (((x1 - x0 + 1).max(1)) as u32) * 256;
    let h = (((y1 - y0 + 1).max(1)) as u32) * 256;
    let mut img: image::RgbImage = image::ImageBuffer::new(w, h);
    for x in x0..=x1 {
        for y in y0..=y1 {
            let p = crate::download::tile_path(cache_root, layer, z, x, y);
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let Ok(t) = image::load_from_memory(&bytes) else { continue };
            let t = t.to_rgb8();
            let dx = ((x - x0).max(0) as u32) * 256;
            let dy = ((y - y0).max(0) as u32) * 256;
            let _ = img.copy_from(&t, dx, dy);
        }
    }
    Ok(img)
}

fn w16(out: &mut [u8], o: usize, v: u16) {
    out[o] = (v & 0xff) as u8;
    out[o + 1] = (v >> 8) as u8;
}
fn w32(out: &mut [u8], o: usize, v: u32) {
    out[o] = (v & 0xff) as u8;
    out[o + 1] = ((v >> 8) & 0xff) as u8;
    out[o + 2] = ((v >> 16) & 0xff) as u8;
    out[o + 3] = ((v >> 24) & 0xff) as u8;
}
fn f64l(out: &mut [u8], o: usize, v: f64) {
    out[o..o + 8].copy_from_slice(&v.to_le_bytes());
}

/// 8 位 RGB 无压缩 GeoTIFF(小端)，带 ModelPixelScale / ModelTiepoint / GeoKeyDirectory(EPSG:4326)
/// tiepoint 采用 GDAL 像素中心约定：像素 (0,0) 中心 -> (west + dx/2, north - dx/2)
pub fn encode_geotiff(rgb: &[u8], w: u32, h: u32, west: f64, north: f64, dx: f64) -> Result<Vec<u8>, String> {
    let n = (w as usize)
        .checked_mul(h as usize)
        .and_then(|v| v.checked_mul(3))
        .ok_or("图像过大")?;
    if rgb.len() < n {
        return Err("像素数据与尺寸不匹配".into());
    }
    const NUM_TAGS: usize = 13;
    let ifd_bytes = 2 + 12 * NUM_TAGS + 4;
    let bps_off = 8 + ifd_bytes;
    let ps_off = bps_off + 6;
    let tp_off = ps_off + 24;
    let gk_off = tp_off + 48;
    let data_off = gk_off + 24;
    let total = data_off + n;
    if total > u32::MAX as usize {
        return Err("图像过大".into());
    }
    let mut out = vec![0u8; total];
    w16(&mut out, 0, 0x4949); // "II"
    w16(&mut out, 2, 42);
    w32(&mut out, 4, 8);
    let mut p = 8usize;
    w16(&mut out, p, NUM_TAGS as u16);
    p += 2;
    let mut tag = |t: u16, ty: u16, c: u32, v: u32, p: &mut usize| {
        w16(&mut out, *p, t);
        w16(&mut out, *p + 2, ty);
        w32(&mut out, *p + 4, c);
        w32(&mut out, *p + 8, v);
        *p += 12;
    };
    tag(256, 3, 1, w as u32, &mut p);
    tag(257, 3, 1, h as u32, &mut p);
    tag(258, 3, 3, bps_off as u32, &mut p);
    tag(259, 3, 1, 1, &mut p); // 无压缩
    tag(262, 3, 1, 2, &mut p); // RGB
    tag(273, 4, 1, data_off as u32, &mut p);
    tag(277, 3, 1, 3, &mut p);
    tag(278, 3, 1, h as u32, &mut p);
    tag(279, 4, 1, n as u32, &mut p);
    tag(284, 3, 1, 1, &mut p); // chunky
    tag(33550, 12, 3, ps_off as u32, &mut p);
    tag(33922, 12, 6, tp_off as u32, &mut p);
    tag(34735, 3, 12, gk_off as u32, &mut p);
    w32(&mut out, p, 0); // next IFD
    w16(&mut out, bps_off, 8);
    w16(&mut out, bps_off + 2, 8);
    w16(&mut out, bps_off + 4, 8);
    f64l(&mut out, ps_off, dx);
    f64l(&mut out, ps_off + 8, dx);
    f64l(&mut out, ps_off + 16, 1.0);
    f64l(&mut out, tp_off, 0.0);
    f64l(&mut out, tp_off + 8, 0.0);
    f64l(&mut out, tp_off + 16, 0.0);
    f64l(&mut out, tp_off + 24, west + dx / 2.0);
    f64l(&mut out, tp_off + 32, north - dx / 2.0);
    f64l(&mut out, tp_off + 40, 0.0);
    let gk = [1u16, 1, 0, 2, 1024, 0, 1, 2, 2048, 0, 1, 4326];
    for (i, v) in gk.iter().enumerate() {
        w16(&mut out, gk_off + i * 2, *v);
    }
    out[data_off..data_off + n].copy_from_slice(&rgb[..n]);
    Ok(out)
}

#[cfg(test)]
mod gtiff_tests {
    use super::*;
    #[test]
    fn geotiff_header_and_pixels() {
        let rgba: Vec<u8> = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0];
        let buf = encode_geotiff(&rgba, 2, 2, 114.0, 30.1, 0.05).unwrap();
        assert_eq!(&buf[0..2], b"II");
        assert_eq!(u16::from_le_bytes(buf[2..4].try_into().unwrap()), 42);
        assert_eq!(u16::from_le_bytes(buf[8..10].try_into().unwrap()), 13);
        assert_eq!(u32::from_le_bytes(buf[18..22].try_into().unwrap()), 2); // width
        assert_eq!(u32::from_le_bytes(buf[30..34].try_into().unwrap()), 2); // height
        let data_off = 272usize;
        assert_eq!(u32::from_le_bytes(buf[78..82].try_into().unwrap()), data_off as u32); // StripOffsets(273) 的值字段
        assert_eq!(&buf[data_off..data_off + 3], &[255, 0, 0]);
        let ps: [u8; 8] = buf[176..184].try_into().unwrap();
        assert_eq!(f64::from_le_bytes(ps), 0.05);
        let tp: [u8; 8] = buf[200 + 24..200 + 32].try_into().unwrap();
        assert!((f64::from_le_bytes(tp) - 114.025).abs() < 1e-9);
    }
}

/// 把 cache_root/tiles/<layer>/ 下的瓦片打包到 out_path
pub fn zip_tiles(cache_root: &Path, layer: &str, out_path: &Path) -> Result<usize, String> {
    let tiles_dir = cache_root.join("tiles").join(layer);
    if !tiles_dir.exists() {
        return Err(format!("没有已下载的瓦片目录: {}", tiles_dir.display()));
    }
    let files = walk(&tiles_dir, &tiles_dir)?;
    if files.is_empty() {
        return Err("瓦片目录为空，请先下载".into());
    }
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = File::create(out_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0usize;
    for (rel, full) in files {
        let mut buf = Vec::new();
        File::open(&full)
            .and_then(|mut f| f.read_to_end(&mut buf))
            .map_err(|e| e.to_string())?;
        zip.start_file(format!("{layer}/{rel}"), opts).map_err(|e| e.to_string())?;
        zip.write_all(&buf).map_err(|e| e.to_string())?;
        count += 1;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(count)
}

fn walk(dir: &Path, root: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p, root)?);
        } else {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
        }
    }
    Ok(out)
}

#[cfg(target_os = "windows")]
pub fn open_in_explorer(path: &Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

#[cfg(not(target_os = "windows"))]
pub fn open_in_explorer(path: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}
