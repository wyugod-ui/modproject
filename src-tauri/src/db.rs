use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Manager;

// ─── 数据结构 ─────────────────────────────────────────────────────────────────

/// 一个 Mod 的入库记录（精简版，不含状态和文件列表）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModRecord {
    /// Mod 唯一 ID（来自 manifest 的 "id" 字段），作为主键
    pub manifest_id: String,
    /// Mod 显示名称（来自 manifest 的 "name" 字段）
    pub name: String,
    /// Mod 作者
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub author: Option<String>,
    /// Mod 版本
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub version: Option<String>,
    /// Mod 描述
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub description: Option<String>,
    /// 是否包含 DLL 代码修改
    pub has_dll: bool,
    /// 是否包含 PCK 资源包
    pub has_pck: bool,
    /// 是否影响游戏平衡
    pub affects_gameplay: bool,
    /// 在 moddata/ 下的真实文件夹名（通常等于 manifest_id）
    pub folder_name: String,
}

/// 返回给前端的 Mod 记录（附加动态计算的激活状态）
#[derive(Debug, Clone, Serialize)]
pub struct ModRecordWithStatus {
    #[serde(flatten)]
    pub record: ModRecord,
    /// 动态计算：game_dir/mods/{manifest_id} 文件夹是否存在
    pub is_active: bool,
}

// ─── 数据库文件名 ─────────────────────────────────────────────────────────────

const DB_FILE: &str = "mods_db.json";

// ─── 辅助：获取路径 ───────────────────────────────────────────────────────────

/// 返回 `app_data_dir/mods_db.json` 的完整路径
pub fn db_path(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取 app_data_dir: {}", e))?;
    Ok(app_data.join(DB_FILE))
}

/// 返回 `app_data_dir/moddata/` 的完整路径
pub fn moddata_dir(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取 app_data_dir: {}", e))?;
    Ok(app_data.join("moddata"))
}

// ─── 基础读写函数 ─────────────────────────────────────────────────────────────

/// 从 `app_data_dir/mods_db.json` 读取所有 Mod 记录。
///
/// - 文件不存在时返回空数组
/// - JSON 解析失败（旧版结构不兼容）时，自动覆盖写入空数组并返回空数组
pub fn read_db(app_handle: &tauri::AppHandle) -> Result<Vec<ModRecord>, String> {
    let path = db_path(app_handle)?;

    if !path.exists() {
        return Ok(vec![]);
    }

    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("读取数据库文件失败 \"{}\": {}", path.display(), e))?;

    match serde_json::from_str::<Vec<ModRecord>>(&content) {
        Ok(records) => Ok(records),
        Err(_) => {
            // 旧版结构不兼容，自动清理并返回空数组
            eprintln!("[db] mods_db.json 结构不兼容（旧版），已自动重置");
            let _ = std::fs::write(&path, "[]");
            Ok(vec![])
        }
    }
}

/// 将 Mod 记录列表序列化并写入 `app_data_dir/mods_db.json`。
/// 若父目录不存在则自动创建。
pub fn save_db(app_handle: &tauri::AppHandle, records: &[ModRecord]) -> Result<(), String> {
    let path = db_path(app_handle)?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建数据库目录失败: {}", e))?;
    }

    let content =
        serde_json::to_string_pretty(records).map_err(|e| format!("序列化数据库失败: {}", e))?;

    std::fs::write(&path, content)
        .map_err(|e| format!("写入数据库文件失败 \"{}\": {}", path.display(), e))?;

    Ok(())
}
