use chrono::Local;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::Manager;
use tauri_plugin_shell::process::CommandEvent;
use tauri_plugin_shell::ShellExt;

use crate::db::{self, ModRecord, ModRecordWithStatus};

// ---------------------------------------------------------------------------
// 临时目录 RAII Guard：离开作用域时自动清理
// ---------------------------------------------------------------------------

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// 生成带时间戳的唯一临时目录路径
fn unique_temp_dir(prefix: &str) -> PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    std::env::temp_dir().join(format!("sts2_{}_{}_{}", prefix, ts, std::process::id()))
}

// ---------------------------------------------------------------------------
// 边车解压辅助函数
// ---------------------------------------------------------------------------

async fn extract_with_7za(
    archive_path: &Path,
    temp_out_dir: &Path,
    app_handle: &tauri::AppHandle,
) -> Result<(), String> {
    let (mut rx, _child) = app_handle
        .shell()
        .sidecar("7za")
        .map_err(|e| format!("无法找到 7za sidecar: {}", e))?
        .args(&[
            "x",
            &archive_path.to_string_lossy(),
            &format!("-o{}", temp_out_dir.to_string_lossy()),
            "-y",
        ])
        .spawn()
        .map_err(|e| format!("执行 7za 解压失败: {}", e))?;

    let mut exit_code = None;
    while let Some(event) = rx.recv().await {
        match event {
            CommandEvent::Terminated(payload) => {
                exit_code = payload.code;
            }
            CommandEvent::Error(err) => return Err(format!("7za 进程错误: {}", err)),
            _ => {}
        }
    }

    if exit_code != Some(0) {
        return Err(format!("7za 解压失败 (exit code: {:?})", exit_code));
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 目录 manifest 探测辅助函数
// ---------------------------------------------------------------------------

fn collect_json_files(
    dir: &PathBuf,
    base: &PathBuf,
    result: &mut Vec<(PathBuf, usize)>,
) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("读取目录失败 \"{}\": {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_json_files(&path, base, result)?;
        } else if path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("json"))
            .unwrap_or(false)
        {
            let relative = path.strip_prefix(base).unwrap_or(&path);
            let depth = relative.components().count().saturating_sub(1);
            result.push((path, depth));
        }
    }
    Ok(())
}

fn probe_dir_manifest(dir: &PathBuf) -> Result<Option<(serde_json::Value, PathBuf)>, String> {
    let mut json_files: Vec<(PathBuf, usize)> = Vec::new();
    collect_json_files(dir, dir, &mut json_files)?;
    json_files.sort_by_key(|(_, depth)| *depth);

    for (path, _) in json_files {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("读取 JSON 文件失败 \"{}\": {}", path.display(), e))?;
        let json: serde_json::Value = match serde_json::from_str(&content) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if json.get("id").is_some() && json.get("name").is_some() {
            let mod_root = path.parent().unwrap_or(dir).to_path_buf();
            return Ok(Some((json, mod_root)));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------------
// 辅助：判断是否为支持的压缩包扩展名
// ---------------------------------------------------------------------------

fn is_archive_extension(ext: &std::ffi::OsStr) -> bool {
    let ext = ext.to_string_lossy().to_lowercase();
    matches!(
        ext.as_str(),
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz"
    )
}

// ---------------------------------------------------------------------------
// 辅助：递归检查目录中是否存在指定扩展名的文件
// ---------------------------------------------------------------------------

fn has_extension_in_dir(dir: &PathBuf, ext: &str) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return false,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(file_ext) = path.extension() {
                if file_ext.eq_ignore_ascii_case(ext) {
                    return true;
                }
            }
        } else if path.is_dir() {
            if has_extension_in_dir(&path, ext) {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// 辅助：递归复制目录
// ---------------------------------------------------------------------------

fn copy_dir_recursive(src: &PathBuf, dst: &PathBuf) -> Result<(), String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("创建目录失败 \"{}\": {}", dst.display(), e))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("读取目录失败 \"{}\": {}", src.display(), e))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录条目失败: {}", e))?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path).map_err(|e| {
                format!(
                    "复制文件失败 \"{}\" -> \"{}\": {}",
                    src_path.display(),
                    dst_path.display(),
                    e
                )
            })?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 核心：真理之根目录导入逻辑
// ---------------------------------------------------------------------------

async fn import_from_directory(
    source_dir: &PathBuf,
    app_handle: &tauri::AppHandle,
    force: bool,
) -> Result<String, String> {
    // 1. 寻找锚点 JSON
    let (json, mod_root) = match probe_dir_manifest(source_dir)? {
        Some(result) => result,
        None => {
            return Err(
                "未找到合法的 Mod 清单文件（需要包含 'id' 和 'name' 字段的 JSON）".to_string(),
            );
        }
    };

    // 2. 提取 manifest 字段
    let manifest_id = json
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "manifest JSON 缺少 'id' 字段".to_string())?
        .to_string();
    let mod_name = json
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&manifest_id)
        .to_string();
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let description = json
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let author = json
        .get("author")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let affects_gameplay = json
        .get("affects_gameplay")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // 3. 查重
    let mut records = db::read_db(app_handle)?;
    let existing = records.iter().any(|r| r.manifest_id == manifest_id);

    if existing && !force {
        return Ok("UpdateRequired".to_string());
    }

    // 4. 覆盖更新时清理旧数据
    if existing && force {
        let moddata_dir = db::moddata_dir(app_handle)?;
        let old_folder = moddata_dir.join(&manifest_id);
        if old_folder.exists() {
            let _ = std::fs::remove_dir_all(&old_folder);
        }
        records.retain(|r| r.manifest_id != manifest_id);
    }

    // 5. 复制到 moddata/{manifest_id}/
    let moddata_dir = db::moddata_dir(app_handle)?;
    let dest_dir = moddata_dir.join(&manifest_id);
    std::fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("创建目标目录失败 \"{}\": {}", dest_dir.display(), e))?;

    let mut options = fs_extra::dir::CopyOptions::new();
    options.content_only = true;
    options.overwrite = true;

    fs_extra::dir::copy(&mod_root, &dest_dir, &options).map_err(|e| {
        format!(
            "复制目录失败 \"{}\" -> \"{}\": {}",
            mod_root.display(),
            dest_dir.display(),
            e
        )
    })?;

    // 6. 检测 has_dll / has_pck 并入库
    let has_dll = has_extension_in_dir(&dest_dir, "dll");
    let has_pck = has_extension_in_dir(&dest_dir, "pck");

    let record = ModRecord {
        manifest_id: manifest_id.clone(),
        name: mod_name,
        author,
        version,
        description,
        has_dll,
        has_pck,
        affects_gameplay,
        folder_name: manifest_id,
    };

    records.push(record);
    db::save_db(app_handle, &records)?;

    Ok("Success".to_string())
}

// ---------------------------------------------------------------------------
// Command 0: open_in_explorer
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn open_in_explorer(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Command 1: scan_game_dir
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn scan_game_dir() -> Option<String> {
    let drives = ["C:", "D:", "E:", "F:", "G:"];
    let steam_subdirs = [
        r"Program Files (x86)\Steam",
        r"Program Files\Steam",
        r"Steam",
        r"SteamLibrary",
    ];
    let game_path = r"steamapps\common\Slay the Spire 2";

    for drive in &drives {
        for steam_sub in &steam_subdirs {
            let candidate = PathBuf::from(format!(r"{}\{}\{}", drive, steam_sub, game_path));
            if candidate.is_dir() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Command 2: check_or_create_mod_dir
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn check_or_create_mod_dir(game_dir: String) -> Result<String, String> {
    let mods_path = PathBuf::from(&game_dir).join("mods");
    if !mods_path.exists() {
        std::fs::create_dir_all(&mods_path)
            .map_err(|e| format!("无法创建 mods 文件夹 \"{}\": {}", mods_path.display(), e))?;
    }
    let canonical = mods_path.canonicalize().map_err(|e| {
        format!(
            "无法解析 mods 文件夹路径 \"{}\": {}",
            mods_path.display(),
            e
        )
    })?;
    Ok(canonical.to_string_lossy().to_string())
}

// ---------------------------------------------------------------------------
// Command 3: scan_save_dir
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn scan_save_dir() -> Result<Vec<String>, String> {
    let save_root = base_steam_save_dir()?;
    if !save_root.exists() {
        return Ok(vec![]);
    }
    let entries = std::fs::read_dir(&save_root)
        .map_err(|e| format!("无法读取存档目录 \"{}\": {}", save_root.display(), e))?;
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录条目失败: {}", e))?;
        let path = entry.path();
        if path.is_dir() {
            result.push(path.to_string_lossy().to_string());
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// Command 3.5: get_base_steam_save_dir
// ---------------------------------------------------------------------------

fn base_steam_save_dir() -> Result<PathBuf, String> {
    let app_data = dirs::data_dir().ok_or_else(|| "无法获取系统 AppData 目录".to_string())?;
    Ok(app_data.join("SlayTheSpire2").join("steam"))
}

#[tauri::command]
pub fn get_base_steam_save_dir() -> Result<String, String> {
    base_steam_save_dir().map(|p| p.to_string_lossy().to_string())
}

// ---------------------------------------------------------------------------
// 异步探测单个压缩包是否为合法 Mod
// ---------------------------------------------------------------------------

async fn probe_archive(
    archive_path: &PathBuf,
    app_handle: &tauri::AppHandle,
) -> Result<Option<()>, String> {
    let temp_dir = unique_temp_dir("probe");
    let _guard = TempDirGuard::new(temp_dir.clone());

    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("创建临时目录失败: {}", e))?;
    extract_with_7za(archive_path, &temp_dir, app_handle).await?;

    match probe_dir_manifest(&temp_dir) {
        Ok(Some(_)) => Ok(Some(())),
        Ok(None) => Ok(None),
        Err(e) => Err(e),
    }
}

// ---------------------------------------------------------------------------
// Command 4: scan_downloaded_mods
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn scan_downloaded_mods(
    download_dir: String,
    app_handle: tauri::AppHandle,
) -> Result<Vec<String>, String> {
    let dir = PathBuf::from(&download_dir);
    if !dir.exists() {
        return Ok(vec![]);
    }
    let entries = std::fs::read_dir(&dir)
        .map_err(|e| format!("无法读取目录 \"{}\": {}", dir.display(), e))?;

    let mut archives = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if path.is_file() {
            if let Some(ext) = path.extension() {
                if is_archive_extension(ext) {
                    match probe_archive(&path, &app_handle).await {
                        Ok(Some(_)) => {
                            archives.push(path.to_string_lossy().to_string());
                        }
                        Ok(None) => {
                            eprintln!("[scan] 跳过无效压缩包: {:?}", path);
                            continue;
                        }
                        Err(e) => {
                            eprintln!("[scan] 跳过无效压缩包: {:?}, 错误: {}", path, e);
                            continue;
                        }
                    }
                }
            }
        }
    }
    Ok(archives)
}

// ---------------------------------------------------------------------------
// Command 5: import_mod_to_library
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn import_mod_to_library(
    zip_path: String,
    force: bool,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    let path = PathBuf::from(&zip_path);

    // 情况 A：直接是目录
    if path.is_dir() {
        return import_from_directory(&path, &app_handle, force).await;
    }

    // 情况 B：是文件（压缩包）
    if !path.is_file() {
        return Err(format!("路径不存在或不是文件: \"{}\"", zip_path));
    }

    let temp_dir = unique_temp_dir("import");
    let _guard = TempDirGuard::new(temp_dir.clone());

    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("创建临时目录失败: {}", e))?;
    extract_with_7za(&path, &temp_dir, &app_handle).await?;
    import_from_directory(&temp_dir, &app_handle, force).await
}

// ---------------------------------------------------------------------------
// Command 6: get_mods_list
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn get_mods_list(
    game_dir: String,
    app_handle: tauri::AppHandle,
) -> Result<Vec<ModRecordWithStatus>, String> {
    let records = db::read_db(&app_handle)?;
    let mods_dir = PathBuf::from(&game_dir).join("mods");
    let result: Vec<ModRecordWithStatus> = records
        .into_iter()
        .map(|record| {
            let mod_folder = mods_dir.join(&record.manifest_id);
            let is_active = mod_folder.is_dir();
            ModRecordWithStatus { record, is_active }
        })
        .collect();
    Ok(result)
}

// ---------------------------------------------------------------------------
// Command 7: activate_mods
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn activate_mods(
    manifest_ids: Vec<String>,
    game_dir: String,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let moddata = db::moddata_dir(&app_handle)?;
        let mods_target = PathBuf::from(&game_dir).join("mods");
        std::fs::create_dir_all(&mods_target).map_err(|e| format!("无法创建 mods 目录: {}", e))?;
        let mut activated = 0usize;
        for manifest_id in &manifest_ids {
            let src = moddata.join(manifest_id);
            let dst = mods_target.join(manifest_id);
            if !src.is_dir() {
                return Err(format!(
                    "moddata 中不存在该 Mod 的文件夹: \"{}\"",
                    src.display()
                ));
            }
            if dst.exists() {
                std::fs::remove_dir_all(&dst)
                    .map_err(|e| format!("清理旧激活目录失败 \"{}\": {}", dst.display(), e))?;
            }
            copy_dir_recursive(&src, &dst)?;
            activated += 1;
        }
        Ok(format!("已激活 {} 个 Mod", activated))
    })
    .await
    .map_err(|e| format!("任务执行失败: {}", e))?
}

// ---------------------------------------------------------------------------
// Command 8: deactivate_mods
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn deactivate_mods(
    manifest_ids: Vec<String>,
    game_dir: String,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mods_dir = PathBuf::from(&game_dir).join("mods");
        let mut deactivated = 0usize;
        for manifest_id in &manifest_ids {
            let mod_folder = mods_dir.join(manifest_id);
            if mod_folder.is_dir() {
                std::fs::remove_dir_all(&mod_folder).map_err(|e| {
                    format!("删除 Mod 文件夹失败 \"{}\": {}", mod_folder.display(), e)
                })?;
                deactivated += 1;
            }
        }
        let _ = &app_handle;
        Ok(format!("已卸载 {} 个 Mod", deactivated))
    })
    .await
    .map_err(|e| format!("任务执行失败: {}", e))?
}

// ---------------------------------------------------------------------------
// Command 9: hard_delete_mods
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn hard_delete_mods(
    manifest_ids: Vec<String>,
    game_dir: String,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let moddata = db::moddata_dir(&app_handle)?;
        let mods_dir = PathBuf::from(&game_dir).join("mods");
        let mut records = db::read_db(&app_handle)?;
        let mut deleted = 0usize;
        let mut remaining: Vec<ModRecord> = Vec::new();
        for record in records.drain(..) {
            if manifest_ids.contains(&record.manifest_id) {
                let mod_folder = mods_dir.join(&record.manifest_id);
                if mod_folder.is_dir() {
                    let _ = std::fs::remove_dir_all(&mod_folder);
                }
                let extract_dir = moddata.join(&record.manifest_id);
                if extract_dir.exists() {
                    std::fs::remove_dir_all(&extract_dir).map_err(|e| {
                        format!("删除 moddata 目录失败 \"{}\": {}", extract_dir.display(), e)
                    })?;
                }
                deleted += 1;
            } else {
                remaining.push(record);
            }
        }
        db::save_db(&app_handle, &remaining)?;
        Ok(format!("已彻底删除 {} 个 Mod", deleted))
    })
    .await
    .map_err(|e| format!("任务执行失败: {}", e))?
}

// ---------------------------------------------------------------------------
// Command 10: handle_drag_drop
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn handle_drag_drop(
    paths: Vec<String>,
    app_handle: tauri::AppHandle,
) -> Result<String, String> {
    let mut imported = 0usize;
    let errors: Vec<String> = Vec::new();

    for path_str in paths {
        let path = PathBuf::from(&path_str);

        let result = if path.is_dir() {
            // 情况 A：直接是目录
            let r = import_from_directory(&path, &app_handle, false).await?;
            if r == "UpdateRequired" {
                import_from_directory(&path, &app_handle, true).await?
            } else {
                r
            }
        } else if path.is_file() {
            // 情况 B：是文件，先解压到临时目录
            let temp_dir = unique_temp_dir("drop");
            let _guard = TempDirGuard::new(temp_dir.clone());

            std::fs::create_dir_all(&temp_dir).map_err(|e| format!("创建临时目录失败: {}", e))?;
            extract_with_7za(&path, &temp_dir, &app_handle).await?;
            let r = import_from_directory(&temp_dir, &app_handle, false).await?;

            let result = if r == "UpdateRequired" {
                // 清理后重新解压并强制覆盖
                let _ = std::fs::remove_dir_all(&temp_dir);
                std::fs::create_dir_all(&temp_dir)
                    .map_err(|e| format!("创建临时目录失败: {}", e))?;
                extract_with_7za(&path, &temp_dir, &app_handle).await?;
                import_from_directory(&temp_dir, &app_handle, true).await?
            } else {
                r
            };

            result
        } else {
            return Err(format!("路径不存在: {}", path_str));
        };

        if result == "Success" {
            imported += 1;
        }
    }

    if !errors.is_empty() {
        return Err(format!(
            "成功导入 {} 个，错误: {}",
            imported,
            errors.join("; ")
        ));
    }

    Ok(format!("成功导入 {} 个 Mod", imported))
}

// ---------------------------------------------------------------------------
// Command 11: factory_reset
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn factory_reset(game_dir: String, app_handle: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        // 1. 读取数据库，清理游戏目录中已激活的 Mod 文件夹
        let records = db::read_db(&app_handle)?;
        let mods_target = PathBuf::from(&game_dir).join("mods");
        for record in &records {
            let mod_folder = mods_target.join(&record.folder_name);
            if mod_folder.exists() {
                std::fs::remove_dir_all(&mod_folder).map_err(|e| {
                    format!(
                        "删除游戏目录 Mod 文件夹失败 \"{}\": {}",
                        mod_folder.display(),
                        e
                    )
                })?;
            }
        }

        // 2. 清理软件私有数据目录
        let app_data = app_handle
            .path()
            .app_data_dir()
            .map_err(|e| format!("无法获取 app_data_dir: {}", e))?;

        let moddata = app_data.join("moddata");
        if moddata.exists() {
            std::fs::remove_dir_all(&moddata)
                .map_err(|e| format!("删除 moddata 目录失败 \"{}\": {}", moddata.display(), e))?;
        }

        let db_file = app_data.join("mods_db.json");
        if db_file.exists() {
            std::fs::remove_file(&db_file)
                .map_err(|e| format!("删除数据库文件失败 \"{}\": {}", db_file.display(), e))?;
        }

        Ok(())
    })
    .await
    .map_err(|e| format!("恢复出厂设置任务执行失败: {}", e))?
}

// ---------------------------------------------------------------------------
// Command 12: backup_vanilla_saves
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn backup_vanilla_saves(
    save_dir: String,
    _app_handle: tauri::AppHandle,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let save_root = PathBuf::from(&save_dir);
        if !save_root.is_dir() {
            return Err(format!("存档目录不存在 \"{}\"", save_root.display()));
        }

        // 严格只收集 profile1/2/3 文件夹，忽略根目录下的 .save 等全局配置
        let mut profiles_to_backup: Vec<PathBuf> = Vec::new();
        for name in ["profile1", "profile2", "profile3"] {
            let profile = save_root.join(name);
            if profile.is_dir() {
                profiles_to_backup.push(profile);
            }
        }

        if profiles_to_backup.is_empty() {
            return Err("未找到任何原版存档（profile1/2/3）".to_string());
        }

        // 生成带时间戳的压缩包名，直接放在 save_dir 根目录下
        let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
        let zip_name = format!("{}_backup.zip", timestamp);
        let zip_path = save_root.join(&zip_name);

        // 写入 ZIP，保留 profileX 作为顶层目录
        let file = std::fs::File::create(&zip_path)
            .map_err(|e| format!("创建压缩包失败 \"{}\": {}", zip_path.display(), e))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o755);

        for profile_dir in &profiles_to_backup {
            add_dir_to_zip(&mut zip, profile_dir, &save_root, options)?;
        }

        zip.finish().map_err(|e| format!("完成压缩包失败: {}", e))?;

        Ok(zip_path.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("备份任务执行失败: {}", e))?
}

fn add_dir_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &PathBuf,
    save_root: &PathBuf,
    options: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("读取目录失败 \"{}\": {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let relative = path
            .strip_prefix(save_root)
            .map_err(|e| format!("计算相对路径失败: {}", e))?;
        let name_in_zip = relative.to_string_lossy().replace('\\', "/");

        if path.is_dir() {
            zip.add_directory(&name_in_zip, options)
                .map_err(|e| format!("ZIP 添加目录失败: {}", e))?;
            add_dir_to_zip(zip, &path, save_root, options)?;
        } else {
            zip.start_file(&name_in_zip, options)
                .map_err(|e| format!("ZIP 写入文件失败: {}", e))?;
            let content = std::fs::read(&path)
                .map_err(|e| format!("读取存档文件失败 \"{}\": {}", path.display(), e))?;
            zip.write_all(&content)
                .map_err(|e| format!("ZIP 写入内容失败: {}", e))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Command 13: sync_vanilla_to_modded
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn sync_vanilla_to_modded(save_dir: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let save_root = PathBuf::from(&save_dir);
        if !save_root.is_dir() {
            return Err(format!("存档目录不存在 \"{}\"", save_root.display()));
        }

        let modded_dir = save_root.join("modded");
        std::fs::create_dir_all(&modded_dir)
            .map_err(|e| format!("创建 modded 目录失败 \"{}\": {}", modded_dir.display(), e))?;

        let mut copied = false;

        // 严格只同步 profile1/2/3 文件夹，忽略根目录下的 .save 等全局配置
        for name in ["profile1", "profile2", "profile3"] {
            let src = save_root.join(name);
            if src.is_dir() {
                let dst = modded_dir.join(name);

                // 清理旧目标目录，防止历史套娃数据污染
                if dst.exists() {
                    std::fs::remove_dir_all(&dst).map_err(|e| {
                        format!(
                            "清理旧 modded 目录失败 \"{}\": {}",
                            dst.display(),
                            e
                        )
                    })?;
                }
                std::fs::create_dir_all(&dst).map_err(|e| {
                    format!("创建目标目录失败 \"{}\": {}", dst.display(), e)
                })?;

                let mut options = fs_extra::dir::CopyOptions::new();
                options.overwrite = true;
                options.content_only = true; // 只复制源目录内部内容，防止套娃
                options.copy_inside = false;

                fs_extra::dir::copy(&src, &dst, &options).map_err(|e| {
                    format!(
                        "复制存档文件夹失败 \"{}\" -> \"{}\": {}",
                        src.display(),
                        dst.display(),
                        e
                    )
                })?;
                copied = true;
            }
        }

        if !copied {
            return Err("未找到任何原版存档可同步（profile1/2/3）".to_string());
        }

        Ok(())
    })
    .await
    .map_err(|e| format!("同步任务执行失败: {}", e))?
}
