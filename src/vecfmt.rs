//! v4.3 矢量格式导出：GeoJSON / KML / CSV(WKT) / Shapefile(Polygon/MultiPolygon)
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VFmt {
    GeoJson,
    Shp,
    Kml,
    Csv,
}

impl VFmt {
    pub fn name(self) -> &'static str {
        match self {
            VFmt::GeoJson => "GeoJSON",
            VFmt::Shp => "SHP",
            VFmt::Kml => "KML",
            VFmt::Csv => "CSV",
        }
    }
}

pub fn first_feature(j: &Value) -> Option<&Value> {
    if j.get("type").and_then(|t| t.as_str()) == Some("FeatureCollection") {
        j.get("features")?.as_array()?.first()
    } else {
        Some(j)
    }
}

fn pt(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    Some([a.get(0)?.as_f64()?, a.get(1)?.as_f64()?])
}

fn parse_ring(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| a.iter().filter_map(pt).collect())
        .unwrap_or_default()
}

/// 返回 Vec<Polygon>，Polygon = Vec<Ring>，Ring = Vec<[lng, lat]>
fn rings_of(geom: &Value) -> Option<Vec<Vec<Vec<[f64; 2]>>>> {
    let t = geom.get("type")?.as_str()?;
    match t {
        "Polygon" => {
            let cs = geom.get("coordinates")?.as_array()?;
            Some(vec![cs.iter().map(parse_ring).collect()])
        }
        "MultiPolygon" => {
            let cs = geom.get("coordinates")?.as_array()?;
            Some(
                cs.iter()
                    .map(|poly| {
                        poly.as_array()
                            .map(|a| a.iter().map(parse_ring).collect())
                            .unwrap_or_default()
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    if r.len() < 2 {
        return 0.0;
    }
    for i in 0..r.len() - 1 {
        a += r[i][0] * r[i + 1][1] - r[i + 1][0] * r[i][1];
    }
    a * 0.5
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn coords_str(r: &[[f64; 2]]) -> String {
    r.iter()
        .map(|c| format!("{},{}", c[0], c[1]))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn to_kml(f: &Value, doc_name: &str) -> String {
    let props = f.get("properties");
    let name = props
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or(doc_name);
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    s.push_str("<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Document><name>");
    s.push_str(&esc(doc_name));
    s.push_str("</name><Placemark><name>");
    s.push_str(&esc(name));
    s.push_str("</name>");
    if let Some(g) = f.get("geometry") {
        if let Some(polys) = rings_of(g) {
            for p in &polys {
                if p.is_empty() {
                    continue;
                }
                s.push_str("<Polygon><outerBoundaryIs><LinearRing><coordinates>");
                s.push_str(&coords_str(&p[0]));
                s.push_str("</coordinates></LinearRing></outerBoundaryIs>");
                for inner in p.iter().skip(1) {
                    s.push_str("<innerBoundaryIs><LinearRing><coordinates>");
                    s.push_str(&coords_str(inner));
                    s.push_str("</coordinates></LinearRing></innerBoundaryIs>");
                }
                s.push_str("</Polygon>");
            }
        } else if g.get("type").and_then(|t| t.as_str()) == Some("LineString") {
            if let Some(cs) = g.get("coordinates").and_then(|c| c.as_array()) {
                let line: Vec<[f64; 2]> = cs.iter().filter_map(pt).collect();
                s.push_str("<LineString><coordinates>");
                s.push_str(&coords_str(&line));
                s.push_str("</coordinates></LineString>");
            }
        } else if g.get("type").and_then(|t| t.as_str()) == Some("Point") {
            if let Some(c) = g.get("coordinates") {
                if let Some(p) = pt(c) {
                    s.push_str(&format!("<Point><coordinates>{},{}</coordinates></Point>", p[0], p[1]));
                }
            }
        }
    }
    s.push_str("</Placemark></Document></kml>");
    s
}

fn wkt_ring(r: &[[f64; 2]]) -> String {
    let inner: Vec<String> = r.iter().map(|c| format!("{} {}", c[0], c[1])).collect();
    format!("({})", inner.join(","))
}

pub fn to_wkt(g: &Value) -> String {
    if let Some(polys) = rings_of(g) {
        let mp: Vec<String> = polys
            .iter()
            .map(|p| {
        let rings: Vec<String> = p.iter().map(|r| wkt_ring(r)).collect();
                format!("({})", rings.join(","))
            })
            .collect();
        if mp.len() == 1 {
            return format!("POLYGON{}", mp[0]);
        }
        return format!("MULTIPOLYGON({})", mp.join(","));
    }
    String::new()
}

pub fn to_csv(f: &Value, code: &str) -> String {
    let name = f
        .get("properties")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("");
    let wkt = to_wkt(f.get("geometry").unwrap_or(&Value::Null));
    format!("name,adcode,WKT\r\n\"{}\",\"{}\",\"{}\"", name, code, wkt)
}

pub struct ShpParts {
    pub shp: Vec<u8>,
    pub shx: Vec<u8>,
    pub dbf: Vec<u8>,
}

pub const PRJ4326: &str = "GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]]";

fn i32be(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn i32le(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn f64le(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn geojson_to_shp(f: &Value) -> Option<ShpParts> {
    let polys = rings_of(f.get("geometry")?)?;
    let mut rings: Vec<Vec<[f64; 2]>> = Vec::new();
    for p in &polys {
        if p.is_empty() {
            continue;
        }
        let mut outer = p[0].clone();
        if ring_area(&outer) >= 0.0 {
            outer.reverse();
        }
        rings.push(outer);
        for inner in p.iter().skip(1) {
            let mut r = inner.clone();
            if ring_area(&r) <= 0.0 {
                r.reverse();
            }
            rings.push(r);
        }
    }
    for r in rings.iter_mut() {
        let unclosed = match (r.first(), r.last()) {
            (Some(a), Some(b)) => a != b,
            _ => true,
        };
        if unclosed {
            if let Some(f0) = r.first().cloned() {
                r.push(f0);
            }
        }
    }
    let npts: usize = rings.iter().map(|r| r.len()).sum();
    let (mut xmin, mut ymin, mut xmax, mut ymax) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for r in &rings {
        for c in r {
            xmin = xmin.min(c[0]);
            xmax = xmax.max(c[0]);
            ymin = ymin.min(c[1]);
            ymax = ymax.max(c[1]);
        }
    }
    let rec_len: i64 = 44 + 4 * rings.len() as i64 + 16 * npts as i64;

    let mut shp: Vec<u8> = Vec::with_capacity(108 + rec_len as usize);
    i32be(&mut shp, 9994);
    for _ in 0..5 {
        i32be(&mut shp, 0);
    }
    i32be(&mut shp, ((100 + 8 + rec_len) / 2) as i32);
    i32le(&mut shp, 1000);
    i32le(&mut shp, 5);
    f64le(&mut shp, xmin);
    f64le(&mut shp, ymin);
    f64le(&mut shp, xmax);
    f64le(&mut shp, ymax);
    shp.extend_from_slice(&[0u8; 32]);
    i32be(&mut shp, 1);
    i32be(&mut shp, (rec_len / 2) as i32);
    i32le(&mut shp, 5);
    f64le(&mut shp, xmin);
    f64le(&mut shp, ymin);
    f64le(&mut shp, xmax);
    f64le(&mut shp, ymax);
    i32le(&mut shp, rings.len() as i32);
    i32le(&mut shp, npts as i32);
    let mut off: i32 = 0;
    for r in &rings {
        i32le(&mut shp, off);
        off += r.len() as i32;
    }
    for r in &rings {
        for c in r {
            f64le(&mut shp, c[0]);
            f64le(&mut shp, c[1]);
        }
    }

    let mut shx: Vec<u8> = Vec::with_capacity(108);
    i32be(&mut shx, 9994);
    for _ in 0..5 {
        i32be(&mut shx, 0);
    }
    i32be(&mut shx, (100 + 8) / 2);
    i32le(&mut shx, 1000);
    i32le(&mut shx, 5);
    f64le(&mut shx, xmin);
    f64le(&mut shx, ymin);
    f64le(&mut shx, xmax);
    f64le(&mut shx, ymax);
    shx.extend_from_slice(&[0u8; 32]);
    i32be(&mut shx, 50); // SHX 偏移以 16 位字为单位：100 字节 = 50 字
    i32be(&mut shx, (rec_len / 2) as i32);

    // ---- DBF (dBase III, ASCII) ----
    let name_ascii: String = f
        .get("properties")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_ascii() { c } else { '?' })
        .collect();
    let adcode: String = f
        .get("properties")
        .and_then(|p| p.get("adcode"))
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .to_string();
    let fields = [("name", 40usize), ("adcode", 12usize)];
    let rec_size: usize = 1 + fields.iter().map(|(_, l)| l).sum::<usize>();
    let hdr_len: usize = 32 + 32 * fields.len() + 1;
    let total = hdr_len + rec_size + 1;
    let mut dbf: Vec<u8> = vec![0u8; total];
    dbf[0] = 0x03;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (now / 86400) as i64;
    let (yy, mm, dd) = date_ymd(days);
    dbf[1] = (yy - 1900) as u8;
    dbf[2] = mm as u8;
    dbf[3] = dd as u8;
    dbf[4..8].copy_from_slice(&1i32.to_le_bytes());
    dbf[8..10].copy_from_slice(&(hdr_len as i16).to_le_bytes());
    dbf[10..12].copy_from_slice(&(rec_size as i16).to_le_bytes());
    let mut q = 32usize;
    for (fname, flen) in fields {
        for (i, ch) in fname.bytes().enumerate() {
            dbf[q + i] = ch;
        }
        dbf[q + 11] = b'C';
        dbf[q + 16] = flen as u8;
        q += 32;
    }
    dbf[q] = 0x0D;
    let mut r = hdr_len;
    dbf[r] = 0x20;
    r += 1;
    let wfix = |dbf: &mut [u8], off: usize, v: &str, len: usize| {
        let b = v.as_bytes();
        for i in 0..len {
            dbf[off + i] = if i < b.len() { b[i] } else { b' ' };
        }
    };
    let nm: String = name_ascii.chars().take(40).collect();
    let ac: String = adcode.chars().take(12).collect();
    wfix(&mut dbf, r, &nm, 40);
    r += 40;
    wfix(&mut dbf, r, &ac, 12);
    dbf[hdr_len + rec_size] = 0x1A;

    Some(ShpParts { shp, shx, dbf })
}

/// 1970-01-01 起的天数 -> (年, 月, 日)
fn date_ymd(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn sanitize(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// 把一个 GeoJSON(Feature 或 FeatureCollection) 按所选格式写入 dir，返回主文件路径
pub fn save_vector(name: &str, code: &str, gj: &Value, fmt: VFmt, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let base = sanitize(&format!("{}_{}", name, code));
    let f = first_feature(gj).unwrap_or(gj);
    match fmt {
        VFmt::GeoJson => {
            let p = dir.join(format!("{base}.geojson"));
            std::fs::write(&p, serde_json::to_string_pretty(gj).unwrap_or_default())
                .map_err(|e| e.to_string())?;
            Ok(p)
        }
        VFmt::Kml => {
            let p = dir.join(format!("{base}.kml"));
            std::fs::write(&p, to_kml(f, name)).map_err(|e| e.to_string())?;
            Ok(p)
        }
        VFmt::Csv => {
            let p = dir.join(format!("{base}.csv"));
            let mut s = String::from("\u{FEFF}");
            s.push_str(&to_csv(f, code));
            std::fs::write(&p, s).map_err(|e| e.to_string())?;
            Ok(p)
        }
        VFmt::Shp => {
            let parts = geojson_to_shp(f).ok_or_else(|| "仅支持 Polygon / MultiPolygon 几何".to_string())?;
            let zip_path = dir.join(format!("{base}.zip"));
            let file = std::fs::File::create(&zip_path).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::FileOptions::<()>::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (fname, data) in [
                (format!("{base}.shp"), parts.shp.as_slice()),
                (format!("{base}.shx"), parts.shx.as_slice()),
                (format!("{base}.dbf"), parts.dbf.as_slice()),
                (format!("{base}.prj"), PRJ4326.as_bytes()),
            ] {
                zip.start_file(fname, opts).map_err(|e| e.to_string())?;
                std::io::Write::write_all(&mut zip, data).map_err(|e| e.to_string())?;
            }
            zip.finish().map_err(|e| e.to_string())?;
            Ok(zip_path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn feat() -> Value {
        serde_json::json!({
            "type": "Feature",
            "properties": {"name": "TestRegion", "adcode": "420100"},
            "geometry": {"type": "Polygon", "coordinates": [
                [[114.0,30.0],[114.1,30.0],[114.1,30.1],[114.0,30.1],[114.0,30.0]],
                [[114.02,30.02],[114.03,30.02],[114.03,30.03],[114.02,30.03],[114.02,30.02]]]
            }
        })
    }
    #[test]
    fn kml_csv_shp() {
        let f = feat();
        assert!(to_kml(&f, "T").contains("<Polygon>"));
        assert!(to_kml(&f, "T").contains("innerBoundaryIs"));
        assert!(to_csv(&f, "420100").contains("POLYGON"));
        let parts = geojson_to_shp(&f).unwrap();
        assert_eq!(parts.shp.len(), 320);
        assert_eq!(parts.shx.len(), 108);
        assert_eq!(parts.dbf.len(), 151);
        assert_eq!(&parts.shp[0..4], &9994i32.to_be_bytes());
        assert_eq!(i32::from_le_bytes(parts.shp[32..36].try_into().unwrap()), 5);
        assert_eq!(i32::from_le_bytes(parts.shp[144..148].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(parts.shp[148..152].try_into().unwrap()), 10);
        assert_eq!(i32::from_be_bytes(parts.shx[100..104].try_into().unwrap()), 50); // SHX 偏移为大端
    }
    #[test]
    fn save_vector_all_formats() {
        let dir = std::env::temp_dir().join("hdmap_vecfmt_test");
        let f = feat();
        for fmt in [VFmt::GeoJson, VFmt::Kml, VFmt::Csv, VFmt::Shp] {
            let p = save_vector("TestRegion", "420100", &f, fmt, &dir).unwrap();
            assert!(p.exists(), "{:?}", p);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
