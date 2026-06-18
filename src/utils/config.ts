import { load, Store } from '@tauri-apps/plugin-store'
import { ref, readonly, type Ref } from 'vue'

// ─── 类型定义 ────────────────────────────────────────────────────────────────

/** 应用配置结构 */
export interface AppConfig {
  /** 游戏本体路径，例如 C:\Program Files\SlayTheSpire */
  game_dir: string
  /** 游戏 mods 文件夹路径，例如 C:\Program Files\SlayTheSpire\mods */
  mod_dir: string
  /** 游戏存档所在路径，例如 C:\Users\xxx\AppData\Roaming\SlayTheSpire */
  save_dir: string
  /** 用户存放下载的 mod 压缩包的扫描路径 */
  download_dir: string
  /** 是否已经进行过首次自动备份原版存档 */
  has_auto_backed_up_saves: boolean
}

/** 配置字段键名 */
export type ConfigKey = keyof AppConfig

// ─── 默认配置 ────────────────────────────────────────────────────────────────

const DEFAULT_CONFIG: AppConfig = {
  game_dir: '',
  mod_dir: '',
  save_dir: '',
  download_dir: '',
  has_auto_backed_up_saves: false,
}

// ─── Store 文件名 ─────────────────────────────────────────────────────────────

const STORE_FILE = 'config.json'

// ─── 内部 Store 实例缓存 ──────────────────────────────────────────────────────

let _store: Store | null = null

/**
 * 获取（或初始化）Store 实例
 * Store 文件保存在系统 AppData 目录下，由 Tauri 自动管理路径。
 */
async function getStore(): Promise<Store> {
  if (!_store) {
    _store = await load(STORE_FILE, {
      defaults: DEFAULT_CONFIG as unknown as Record<string, unknown>,
      autoSave: true,
    })
  }
  return _store
}

// ─── 基础读写函数 ─────────────────────────────────────────────────────────────

/**
 * 从 store 读取所有配置，缺失字段自动填充默认值
 */
export async function loadConfig(): Promise<AppConfig> {
  const store = await getStore()
  const config: AppConfig = { ...DEFAULT_CONFIG }

  for (const key of Object.keys(DEFAULT_CONFIG) as ConfigKey[]) {
    const value = await store.get<AppConfig[typeof key]>(key)
    if (value !== null && value !== undefined) {
      ;(config as Record<ConfigKey, AppConfig[ConfigKey]>)[key] = value
    }
  }

  return config
}

/**
 * 将整个配置对象写入 store（会覆盖所有字段）
 * @param config 要保存的配置对象
 */
export async function saveConfig(config: Partial<AppConfig>): Promise<void> {
  const store = await getStore()

  for (const key of Object.keys(config) as ConfigKey[]) {
    const value = config[key]
    if (value !== undefined) {
      await store.set(key, value)
    }
  }

  await store.save()
}

/**
 * 读取单个配置字段
 * @param key 字段名
 * @returns 字段值，若不存在则返回默认值（空字符串）
 */
export async function getConfigField<T = string>(key: ConfigKey): Promise<T> {
  const store = await getStore()
  const value = await store.get<T>(key)
  return value ?? (DEFAULT_CONFIG[key] as unknown as T)
}

/**
 * 写入单个配置字段
 * @param key   字段名
 * @param value 字段值
 */
export async function setConfigField<T = string>(key: ConfigKey, value: T): Promise<void> {
  const store = await getStore()
  await store.set(key, value)
  await store.save()
}

/**
 * 重置所有配置为默认值
 */
export async function resetConfig(): Promise<void> {
  await saveConfig(DEFAULT_CONFIG)
}

// ─── Vue3 Composable ──────────────────────────────────────────────────────────

/**
 * Vue3 Composable：响应式配置管理
 *
 * @example
 * ```vue
 * <script setup lang="ts">
 * import { useConfig } from '@/utils/config'
 *
 * const { config, loading, updateField, save } = useConfig()
 * </script>
 * ```
 */
export function useConfig() {
  const config: Ref<AppConfig> = ref({ ...DEFAULT_CONFIG })
  const loading = ref(false)
  const error = ref<string | null>(null)

  /**
   * 从 store 加载配置到响应式对象
   */
  async function load() {
    loading.value = true
    error.value = null
    try {
      config.value = await loadConfig()
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
      console.error('[useConfig] 加载配置失败:', e)
    } finally {
      loading.value = false
    }
  }

  /**
   * 将当前响应式配置保存到 store
   */
  async function save() {
    loading.value = true
    error.value = null
    try {
      await saveConfig(config.value)
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
      console.error('[useConfig] 保存配置失败:', e)
    } finally {
      loading.value = false
    }
  }

  /**
   * 更新单个字段并立即持久化
   * @param key   字段名
   * @param value 新值
   */
  async function updateField(key: ConfigKey, value: AppConfig[typeof key]) {
    ;(config.value as Record<ConfigKey, AppConfig[ConfigKey]>)[key] = value
    try {
      await setConfigField(key, value)
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
      console.error(`[useConfig] 更新字段 "${key}" 失败:`, e)
    }
  }

  // 初始化时自动加载
  load()

  return {
    /** 响应式配置对象（可直接绑定到表单） */
    config,
    /** 是否正在加载/保存 */
    loading: readonly(loading),
    /** 错误信息 */
    error: readonly(error),
    /** 重新从 store 加载配置 */
    load,
    /** 保存当前配置到 store */
    save,
    /** 更新单个字段并立即持久化 */
    updateField,
  }
}
