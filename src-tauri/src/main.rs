use calamine::{open_workbook_auto, Reader};
use rust_xlsxwriter::Workbook;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_SHEET_BYTES: u64 = 100 * 1024 * 1024;
const AUDIO: &[&str] = &["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "aiff", "wma", "ac3"];

fn kind(ext: &str) -> Option<&'static str> {
    match ext {
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tiff" | "tif" | "ico" | "heic" | "avif" | "jp2" | "pdf" => Some("img"),
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "aiff" | "wma" | "ac3" => Some("aud"),
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg" | "3gp" | "ts" | "ogv" => Some("vid"),
        "md" | "html" | "docx" | "txt" | "odt" | "epub" | "rtf" | "doc" => Some("doc"),
        "csv" | "xlsx" => Some("sheet"),
        _ => None,
    }
}

// Output formats the UI offers. Anything else is rejected, so the frontend can never choose an arbitrary extension.
fn targets(k: &str) -> &'static [&'static str] {
    match k {
        "img" => &["jpg", "png", "webp", "gif", "bmp", "tiff", "ico", "avif", "jp2", "pdf"],
        "aud" => &["mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "aiff", "wma", "ac3"],
        "vid" => &["mp4", "mkv", "webm", "mov", "avi", "wmv", "flv", "m4v", "mpg", "gif", "mp3", "wav", "m4a"],
        "doc" => &["docx", "html", "txt", "odt", "rtf", "doc", "md", "epub"],
        "sheet" => &["xlsx", "csv"],
        _ => &[],
    }
}

// Programs are looked up in fixed folders only. The PATH variable is never used.
fn tool(name: &str) -> Result<PathBuf, String> {
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        let p = Path::new(d).join(name);
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(format!("{name} is not installed"))
}

fn sys(name: &str) -> PathBuf {
    Path::new("/usr/bin").join(name)
}

fn out_path(src: &Path, ext: &str) -> PathBuf {
    let mut dst = src.with_extension(ext);
    let mut n = 1;
    // symlink_metadata also catches dangling symlinks, so we never write through one
    while std::fs::symlink_metadata(&dst).is_ok() {
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
        dst = src.with_file_name(format!("{stem}-converted{n}.{ext}"));
        n += 1;
    }
    dst
}

fn last_line(bytes: &[u8], fallback: &str) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn run(prog: &Path, args: &[&str]) -> Result<(), String> {
    let out = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not start {}: {e}", prog.display()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(last_line(&out.stderr, "conversion failed"))
    }
}

fn probe(file: &str, stream: &str) -> String {
    let Ok(p) = tool("ffprobe") else { return String::new() };
    Command::new(p)
        .args(["-v", "error", "-protocol_whitelist", "file", "-select_streams", stream, "-show_entries", "stream=codec_name", "-of", "csv=p=0", file])
        .stdin(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().to_string())
        .unwrap_or_default()
}

fn duration(file: &str) -> Option<f64> {
    let p = tool("ffprobe").ok()?;
    let o = Command::new(p)
        .args(["-v", "error", "-protocol_whitelist", "file", "-show_entries", "format=duration", "-of", "csv=p=0", file])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok().filter(|d| *d > 0.0)
}

// Runs ffmpeg and reports progress (0.0 to 1.0) while it works.
// -n never overwrites, -protocol_whitelist file blocks network and other protocols on the input.
fn ffmpeg(emit: &dyn Fn(f64), src: &str, post: &[&str], dst: &str) -> Result<(), String> {
    let total = duration(src);
    let mut args: Vec<&str> = vec![
        "-nostdin", "-n", "-loglevel", "error", "-nostats", "-progress", "pipe:1", "-protocol_whitelist", "file", "-i", src,
    ];
    args.extend_from_slice(post);
    args.push(dst);
    let mut child = Command::new(tool("ffmpeg")?)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not start ffmpeg: {e}"))?;
    let err = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(e) = err {
            let _ = e.take(65536).read_to_end(&mut buf);
        }
        buf
    });
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let (Some(v), Some(t)) = (line.strip_prefix("out_time_us="), total) {
                if let Ok(us) = v.trim().parse::<f64>() {
                    emit((us / 1e6 / t).clamp(0.0, 1.0));
                }
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let stderr = reader.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(last_line(&stderr, "ffmpeg failed"))
    }
}

// Highest-quality encoder settings for each output format.
// Lossless formats (PNG, BMP, TIFF, FLAC) need none.
fn quality_args(ext: &str) -> Vec<&'static str> {
    match ext {
        "jpg" | "jpeg" => vec!["-q:v", "1"],
        "webp" => vec!["-lossless", "1"],
        "avif" => vec!["-c:v", "libaom-av1", "-crf", "10", "-b:v", "0"],
        "mp3" => vec!["-c:a", "libmp3lame", "-q:a", "0"],
        "m4a" | "aac" => vec!["-c:a", "aac", "-b:a", "320k"],
        "ogg" => vec!["-c:a", "libvorbis", "-q:a", "10"],
        "opus" => vec!["-c:a", "libopus", "-b:a", "256k"],
        "wma" => vec!["-c:a", "wmav2", "-b:a", "320k"],
        "ac3" => vec!["-c:a", "ac3", "-b:a", "640k"],
        "wav" => vec!["-c:a", "pcm_s24le"],
        "aiff" => vec!["-c:a", "pcm_s24be"],
        "mp4" | "m4v" | "mov" | "avi" | "flv" => vec![
            "-c:v", "libx264", "-crf", "14", "-preset", "slow", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "320k",
        ],
        "webm" => vec!["-c:v", "libvpx-vp9", "-crf", "15", "-b:v", "0", "-c:a", "libopus", "-b:a", "256k"],
        "wmv" => vec!["-c:v", "wmv2", "-b:v", "20M", "-c:a", "wmav2", "-b:a", "320k"],
        "mpg" | "mpeg" => vec!["-q:v", "1", "-q:a", "0"],
        _ => vec![],
    }
}

// True when the video can be moved into the new container without re-encoding.
fn can_copy(src: &str, ext: &str) -> bool {
    match ext {
        "mkv" => true,
        "mp4" | "m4v" | "mov" => {
            let v = probe(src, "v:0");
            let a = probe(src, "a:0");
            v == "h264" && (a.is_empty() || ["aac", "mp3", "ac3", "eac3", "alac"].contains(&a.as_str()))
        }
        _ => false,
    }
}

fn csv_to_xlsx(src: &str, dst: &str) -> Result<(), String> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_path(src)
        .map_err(|e| e.to_string())?;
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    for (r, rec) in rdr.records().enumerate() {
        let rec = rec.map_err(|e| e.to_string())?;
        for (c, field) in rec.iter().enumerate() {
            let t = field.trim();
            let keep_text = t.len() > 1 && t.starts_with('0') && !t.starts_with("0.");
            match t.parse::<f64>() {
                Ok(n) if !t.is_empty() && n.is_finite() && !keep_text => {
                    ws.write_number(r as u32, c as u16, n).map_err(|e| e.to_string())?;
                }
                // always written as plain text, never as a formula
                _ => {
                    ws.write_string(r as u32, c as u16, field).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    wb.save(dst).map_err(|e| e.to_string())
}

fn xlsx_to_csv(src: &str, dst: &str) -> Result<(), String> {
    let mut wb = open_workbook_auto(src).map_err(|e| e.to_string())?;
    let range = wb
        .worksheet_range_at(0)
        .ok_or("No sheets found")?
        .map_err(|e| e.to_string())?;
    let mut w = csv::Writer::from_path(dst).map_err(|e| e.to_string())?;
    for row in range.rows() {
        let rec: Vec<String> = row.iter().map(|c| c.to_string()).collect();
        w.write_record(&rec).map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())
}

fn convert_sync(emit: &dyn Fn(f64), path: &str, ext: &str) -> Result<String, String> {
    let src = PathBuf::from(path);
    if !src.is_absolute() {
        return Err("Invalid file path".to_string());
    }
    let meta = std::fs::metadata(&src).map_err(|_| "Cannot read file".to_string())?;
    if !meta.is_file() {
        return Err("Not a file".to_string());
    }
    let src_ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let k = kind(&src_ext).ok_or_else(|| "Unsupported file type".to_string())?;
    if !targets(k).contains(&ext) {
        return Err("Unsupported output format".to_string());
    }
    if k == "sheet" && meta.len() > MAX_SHEET_BYTES {
        return Err("Spreadsheet is too large (100 MB max)".to_string());
    }
    let dst = out_path(&src, ext);
    let s = src.to_string_lossy().to_string();
    let d = dst.to_string_lossy().to_string();
    match k {
        "img" => {
            if src_ext == "heic" || src_ext == "pdf" || ext == "pdf" {
                let fmt = if ext == "jpg" { "jpeg" } else { ext };
                if fmt == "jpeg" {
                    run(&sys("sips"), &["-s", "format", "jpeg", "-s", "formatOptions", "best", &s, "--out", &d])?
                } else {
                    run(&sys("sips"), &["-s", "format", fmt, &s, "--out", &d])?
                }
            } else if ext == "ico" {
                ffmpeg(emit, &s, &["-vf", "scale=256:256:force_original_aspect_ratio=decrease"], &d)?
            } else {
                let mut post: Vec<&str> = quality_args(ext);
                if ext != "gif" {
                    post.extend(["-frames:v", "1"]);
                }
                ffmpeg(emit, &s, &post, &d)?
            }
        }
        "aud" | "vid" => {
            if k == "vid" && can_copy(&s, ext) {
                if ffmpeg(emit, &s, &["-c", "copy"], &d).is_ok() {
                    return Ok(d);
                }
                let _ = std::fs::remove_file(&dst);
            }
            let mut post: Vec<&str> = Vec::new();
            if AUDIO.contains(&ext) {
                post.push("-vn");
            }
            post.extend(quality_args(ext));
            ffmpeg(emit, &s, &post, &d)?
        }
        "sheet" => {
            if src_ext == "csv" && ext == "xlsx" {
                csv_to_xlsx(&s, &d)?
            } else if src_ext == "xlsx" && ext == "csv" {
                xlsx_to_csv(&s, &d)?
            } else {
                return Err("Choose the other format".to_string());
            }
        }
        _ => {
            let tu = ["txt", "html", "docx", "odt", "rtf", "doc"];
            if tu.contains(&src_ext.as_str()) && tu.contains(&ext) {
                // -noload: do not fetch files or URLs referenced inside the document
                run(&sys("textutil"), &["-noload", "-convert", ext, &s, "-output", &d])?
            } else {
                // --sandbox: pandoc may not read or write anything except the input and output
                run(&tool("pandoc")?, &["--sandbox", &s, "-o", &d])?
            }
        }
    }
    Ok(d)
}

use tauri::Emitter;

#[tauri::command]
async fn convert(app: tauri::AppHandle, path: String, ext: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let emit = |p: f64| {
            let _ = app.emit("progress", p);
        };
        convert_sync(&emit, &path, &ext)
    })
    .await
    .map_err(|_| "Conversion failed unexpectedly".to_string())?
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![convert])
        .run(tauri::generate_context!())
        .expect("error while running app");
}
