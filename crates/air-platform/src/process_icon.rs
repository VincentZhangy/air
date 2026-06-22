use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessIcon {
    pub png_path: PathBuf,
}

#[cfg(target_os = "windows")]
pub fn cached_icon_for_process_path(process_path: &str) -> Option<ProcessIcon> {
    windows::cached_icon_for_process_path(process_path)
}

#[cfg(target_os = "linux")]
pub fn cached_icon_for_process_path(process_path: &str) -> Option<ProcessIcon> {
    linux::cached_icon_for_process_path(process_path)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn cached_icon_for_process_path(_process_path: &str) -> Option<ProcessIcon> {
    None
}

#[cfg(target_os = "windows")]
mod windows {
    use std::collections::hash_map::DefaultHasher;
    use std::fs;
    use std::hash::{Hash, Hasher};
    use std::path::{Path, PathBuf};

    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, ImageEncoder};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDC, GetDIBits, HGDIOBJ, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DI_NORMAL, DestroyIcon, DrawIconEx, HICON, PrivateExtractIconsW,
    };

    use super::ProcessIcon;

    const ICON_SIZE: i32 = 64;

    pub(super) fn cached_icon_for_process_path(process_path: &str) -> Option<ProcessIcon> {
        let source = Path::new(process_path);
        if !source.is_file() {
            return None;
        }
        let cache_path = cache_path_for(source);
        if cache_path.is_file() || write_icon_png(source, &cache_path).is_ok() {
            Some(ProcessIcon {
                png_path: cache_path,
            })
        } else {
            None
        }
    }

    fn cache_path_for(source: &Path) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        source
            .to_string_lossy()
            .to_ascii_lowercase()
            .hash(&mut hasher);
        let file_name = format!("{:016x}-{ICON_SIZE}.png", hasher.finish());
        std::env::temp_dir()
            .join("air")
            .join("process-icons")
            .join(file_name)
    }

    fn write_icon_png(source: &Path, cache_path: &Path) -> Result<(), String> {
        if let Some(parent) = cache_path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let icon = extract_file_icon(source)?;
        let pixels = icon_to_rgba(icon, ICON_SIZE, ICON_SIZE);
        unsafe {
            // SHGetFileInfoW 返回的 HICON 由调用方负责销毁；这里在像素复制完成后立即释放。
            DestroyIcon(icon);
        }
        let pixels = pixels?;
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(
                &pixels,
                ICON_SIZE as u32,
                ICON_SIZE as u32,
                ExtendedColorType::Rgba8,
            )
            .map_err(|error| error.to_string())?;
        fs::write(cache_path, png).map_err(|error| error.to_string())
    }

    fn extract_file_icon(source: &Path) -> Result<HICON, String> {
        let mut wide = source
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let mut icon = std::ptr::null_mut();
        let extracted = unsafe {
            PrivateExtractIconsW(
                wide.as_ptr(),
                0,
                ICON_SIZE,
                ICON_SIZE,
                &mut icon,
                std::ptr::null_mut(),
                1,
                0,
            )
        };
        if extracted > 0 && !icon.is_null() {
            // Windows 可执行文件通常内置多尺寸图标；优先按显示尺寸以上抽取，避免 32px 被 UI 放大后发虚。
            return Ok(icon);
        }

        let mut info = SHFILEINFOW::default();
        let result = unsafe {
            SHGetFileInfoW(
                wide.as_mut_ptr(),
                0,
                &mut info,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if result == 0 || info.hIcon.is_null() {
            Err("failed to extract process icon".into())
        } else {
            Ok(info.hIcon)
        }
    }

    fn icon_to_rgba(icon: HICON, width: i32, height: i32) -> Result<Vec<u8>, String> {
        let null_hwnd = std::ptr::null_mut();
        let screen_dc = unsafe { GetDC(null_hwnd) };
        if screen_dc.is_null() {
            return Err("failed to get screen dc".into());
        }
        let memory_dc = unsafe { CreateCompatibleDC(screen_dc) };
        if memory_dc.is_null() {
            unsafe {
                ReleaseDC(null_hwnd, screen_dc);
            }
            return Err("failed to create memory dc".into());
        }
        let bitmap = unsafe { CreateCompatibleBitmap(screen_dc, width, height) };
        if bitmap.is_null() {
            unsafe {
                DeleteDC(memory_dc);
                ReleaseDC(null_hwnd, screen_dc);
            }
            return Err("failed to create icon bitmap".into());
        }

        let old = unsafe { SelectObject(memory_dc, bitmap as HGDIOBJ) };
        let drawn = unsafe {
            DrawIconEx(
                memory_dc,
                0,
                0,
                icon,
                width,
                height,
                0,
                std::ptr::null_mut(),
                DI_NORMAL,
            )
        };
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize =
            std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bgra = vec![0_u8; (width * height * 4) as usize];
        let copied = if drawn != 0 {
            unsafe {
                GetDIBits(
                    memory_dc,
                    bitmap,
                    0,
                    height as u32,
                    bgra.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                )
            }
        } else {
            0
        };

        unsafe {
            SelectObject(memory_dc, old);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(memory_dc);
            ReleaseDC(null_hwnd, screen_dc);
        }

        if copied == 0 {
            return Err("failed to copy icon pixels".into());
        }

        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        Ok(bgra)
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::hash_map::DefaultHasher;
    use std::fs;
    use std::hash::{Hash, Hasher};
    use std::io::{BufRead, Write};
    use std::path::{Path, PathBuf};

    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, ImageEncoder};

    use super::ProcessIcon;

    const ICON_SIZE: u32 = 64;
    const ICON_SEARCH_SIZES: &[&str] =
        &["256x256", "128x128", "96x96", "64x64", "48x48", "scalable"];

    /// 通过 freedesktop.org 规范查找进程对应的应用图标。
    ///
    /// 流程：从进程路径提取程序名 → 查找 .desktop 文件 → 解析 Icon= 字段 →
    /// 在标准图标目录中查找 PNG → 缩放到 64px 并缓存到临时目录。
    pub(super) fn cached_icon_for_process_path(process_path: &str) -> Option<ProcessIcon> {
        let source = Path::new(process_path);
        let program_name = source.file_name()?.to_str()?;

        let cache_path = cache_path_for(source);
        if cache_path.is_file() {
            return Some(ProcessIcon {
                png_path: cache_path,
            });
        }

        let icon_path = find_icon_for_program(program_name)?;
        if write_cached_icon(&icon_path, &cache_path).is_ok() {
            Some(ProcessIcon {
                png_path: cache_path,
            })
        } else {
            None
        }
    }

    fn cache_path_for(source: &Path) -> PathBuf {
        let mut hasher = DefaultHasher::new();
        source
            .to_string_lossy()
            .to_ascii_lowercase()
            .hash(&mut hasher);
        let file_name = format!("{:016x}-{ICON_SIZE}.png", hasher.finish());
        std::env::temp_dir()
            .join("air")
            .join("process-icons")
            .join(file_name)
    }

    fn find_icon_for_program(program_name: &str) -> Option<PathBuf> {
        let icon_name = find_desktop_icon_name(program_name)?;
        find_icon_file(&icon_name)
    }

    /// 在标准 .desktop 文件目录中查找程序名对应的 Icon= 字段值。
    fn find_desktop_icon_name(program_name: &str) -> Option<String> {
        let search_dirs = desktop_search_dirs();
        let name_lower = program_name.to_ascii_lowercase();

        for dir in &search_dirs {
            let entries = fs::read_dir(dir).ok()?;
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.extension().is_some_and(|ext| ext == "desktop") {
                    continue;
                }
                let file_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                // 匹配文件名包含程序名的 .desktop 文件
                if !file_name.contains(&name_lower) {
                    continue;
                }
                if let Some(icon) = parse_desktop_icon_field(&path) {
                    return Some(icon);
                }
            }
        }
        None
    }

    fn desktop_search_dirs() -> Vec<PathBuf> {
        let mut dirs = vec![
            PathBuf::from("/usr/share/applications"),
            PathBuf::from("/usr/local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        ];
        if let Some(base) = directories::BaseDirs::new() {
            dirs.push(base.data_dir().join("applications"));
            dirs.push(
                base.home_dir()
                    .join(".local")
                    .join("share")
                    .join("flatpak")
                    .join("exports")
                    .join("share")
                    .join("applications"),
            );
        }
        dirs
    }

    /// 解析 .desktop 文件中的 Icon= 字段。
    fn parse_desktop_icon_field(path: &Path) -> Option<String> {
        let file = fs::File::open(path).ok()?;
        let reader = std::io::BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(value) = line.strip_prefix("Icon=") {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        None
    }

    /// 在 freedesktop 标准图标目录中查找指定名称的图标文件。
    fn find_icon_file(icon_name: &str) -> Option<PathBuf> {
        // 如果 icon_name 是绝对路径，直接返回
        let icon_path = Path::new(icon_name);
        if icon_path.is_absolute() && icon_path.is_file() {
            return Some(icon_path.to_path_buf());
        }

        let search_dirs = icon_search_dirs();
        for dir in &search_dirs {
            for size in ICON_SEARCH_SIZES {
                for ext in &["png", "svg", "xpm"] {
                    let candidate = dir
                        .join("hicolor")
                        .join(size)
                        .join("apps")
                        .join(format!("{icon_name}.{ext}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
            // pixmaps 目录下没有尺寸子目录
            for ext in &["png", "svg", "xpm"] {
                let candidate = dir.join("pixmaps").join(format!("{icon_name}.{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn icon_search_dirs() -> Vec<PathBuf> {
        let mut dirs = vec![PathBuf::from("/usr/share/icons")];
        if let Some(base) = directories::BaseDirs::new() {
            dirs.push(base.data_dir().join("icons"));
        }
        dirs
    }

    /// 将源图标缩放到 64px 并写入缓存目录。
    fn write_cached_icon(source: &Path, cache_path: &Path) -> Result<(), String> {
        if let Some(parent) = cache_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        let image = image::open(source).map_err(|e| e.to_string())?;
        let rgba = image
            .resize_exact(ICON_SIZE, ICON_SIZE, image::imageops::FilterType::Lanczos3)
            .to_rgba8();

        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(&rgba, ICON_SIZE, ICON_SIZE, ExtendedColorType::Rgba8)
            .map_err(|e| e.to_string())?;

        // 原子写入
        let tmp_path = cache_path.with_extension("tmp");
        let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
        file.write_all(&png).map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&tmp_path, cache_path).map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parse_icon_field_from_desktop_file() {
            let dir = tempfile::tempdir().unwrap();
            let desktop_path = dir.path().join("test.desktop");
            fs::write(
                &desktop_path,
                "[Desktop Entry]\nType=Application\nName=Test\nIcon=test-icon\n",
            )
            .unwrap();

            let icon = parse_desktop_icon_field(&desktop_path);
            assert_eq!(icon.as_deref(), Some("test-icon"));
        }

        #[test]
        fn parse_icon_field_returns_none_when_missing() {
            let dir = tempfile::tempdir().unwrap();
            let desktop_path = dir.path().join("test.desktop");
            fs::write(
                &desktop_path,
                "[Desktop Entry]\nType=Application\nName=Test\n",
            )
            .unwrap();

            let icon = parse_desktop_icon_field(&desktop_path);
            assert!(icon.is_none());
        }
    }
}
