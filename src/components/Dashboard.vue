<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted, reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { loadConfig, saveConfig, setConfigField, useConfig } from '../utils/config'
import {
  ScanLine, FolderOpen, RefreshCw, Zap, Trash2, Flame,
  Package, CheckCircle2, Clock, ChevronDown, AlertTriangle,
  Settings, ToggleLeft, ToggleRight, Languages, Wrench, Save, ArrowRightLeft, FolderSearch
} from 'lucide-vue-next'
import SettingsModal from './SettingsModal.vue'

// ── 类型定义 ──────────────────────────────────────────────────────────────────

interface ModRecord {
  manifest_id: string
  name: string
  author?: string
  version?: string
  description?: string
  has_dll: boolean
  has_pck: boolean
  affects_gameplay: boolean
  folder_name: string
  is_active: boolean
}

// ── 状态 ──────────────────────────────────────────────────────────────────────
const mods = ref<ModRecord[]>([])
const selectedIds = ref<Set<string>>(new Set())
const expandedMods = ref<Set<string>>(new Set())
const isScanning = ref(false)
const isImporting = ref(false)
const isRefreshing = ref(false)
const isBatchProcessing = ref(false)
const singleProcessing = ref<string | null>(null) // 正在单体操作的 manifest_id
const importingFile = ref('')
const errorMsg = ref('')
const toastMsg = ref('')
const showSettings = ref(false)
const showSaveToolbox = ref(false)
const isDragging = ref(false)
let toastTimer: ReturnType<typeof setTimeout> | null = null

const { config } = useConfig()
const isSaveToolboxLoading = ref(false)

// ── 存档工具箱结果弹窗 ────────────────────────────────────────────────────────
const showSyncResult = ref(false)
const showBackupResult = ref(false)

async function openSaveDir() {
  const saveDir = config.value.save_dir
  if (!saveDir) return
  try {
    await invoke('open_in_explorer', { path: saveDir })
  } catch (e) {
    console.error('[Dashboard] 打开存档目录失败:', e)
  }
  showBackupResult.value = false
}

// ── 翻译状态与缓存 ────────────────────────────────────────────────────────────
const translationCache = reactive(new Map<string, string>())
const isTranslating = reactive(new Map<string, boolean>())
const showTranslation = reactive(new Map<string, boolean>())

async function translateDescription(mod: ModRecord) {
  if (!mod.description || mod.description.length < 5) return

  if (translationCache.has(mod.manifest_id)) {
    showTranslation.set(mod.manifest_id, true)
    return
  }

  isTranslating.set(mod.manifest_id, true)
  try {
    const res = await fetch(
      `https://api.mymemory.translated.net/get?q=${encodeURIComponent(mod.description)}&langpair=autodetect|zh-CN`
    )
    const data = await res.json()
    const translatedText = data?.responseData?.translatedText
    if (translatedText && typeof translatedText === 'string' && !translatedText.startsWith('MYMEMORY')) {
      translationCache.set(mod.manifest_id, translatedText)
      showTranslation.set(mod.manifest_id, true)
    } else {
      showToast('翻译失败，请稍后再试')
    }
  } catch (e) {
    showToast('翻译失败，请稍后再试')
  } finally {
    isTranslating.set(mod.manifest_id, false)
  }
}

function toggleShowTranslation(mod: ModRecord) {
  const current = showTranslation.get(mod.manifest_id) ?? false
  showTranslation.set(mod.manifest_id, !current)
}

// ── Toast 提示 ────────────────────────────────────────────────────────────────
function showToast(msg: string) {
  toastMsg.value = msg
  if (toastTimer) clearTimeout(toastTimer)
  toastTimer = setTimeout(() => { toastMsg.value = '' }, 3000)
}

// ── 多选逻辑 ──────────────────────────────────────────────────────────────────
const selectedCount = computed(() => selectedIds.value.size)
const allSelected = computed(() =>
  mods.value.length > 0 && mods.value.every(m => selectedIds.value.has(m.manifest_id))
)
const selectedManifestIds = computed(() => [...selectedIds.value])

function toggleSelect(id: string) {
  const s = new Set(selectedIds.value)
  if (s.has(id)) s.delete(id)
  else s.add(id)
  selectedIds.value = s
}

function toggleSelectAll() {
  if (allSelected.value) {
    selectedIds.value = new Set()
  } else {
    selectedIds.value = new Set(mods.value.map(m => m.manifest_id))
  }
}

function clearSelection() {
  selectedIds.value = new Set()
}

// ── 折叠面板逻辑 ──────────────────────────────────────────────────────────────
function toggleExpand(id: string) {
  const s = new Set(expandedMods.value)
  if (s.has(id)) s.delete(id)
  else s.add(id)
  expandedMods.value = s
}

// ── 读取 Mod 列表 (传入 game_dir 以动态计算 is_active) ───────────────────────
async function fetchMods() {
  try {
    const config = await loadConfig()
    const gameDir = config.game_dir || ''
    const list = await invoke<ModRecord[]>('get_mods_list', { gameDir })
    mods.value = list
  } catch (e) {
    errorMsg.value = `读取 Mod 列表失败: ${e}`
  }
}

let unlistenDragDrop: (() => void) | null = null

function preventDefaultDrag(e: DragEvent) {
  e.preventDefault()
}

onMounted(async () => {
  fetchMods()

  // 阻止 WebView 默认拖放行为（避免鼠标变成禁止符号）
  window.addEventListener('dragover', preventDefaultDrag)
  window.addEventListener('drop', preventDefaultDrag)

  // Tauri v2 官方推荐的拖拽事件 API
  unlistenDragDrop = await getCurrentWindow().onDragDropEvent((event) => {
    const payload = event.payload as any

    if (payload.type === 'enter') {
      isDragging.value = true
    } else if (payload.type === 'leave') {
      isDragging.value = false
    } else if (payload.type === 'drop') {
      // 强制关闭遮罩，绝不卡死
      isDragging.value = false

      // API 兼容判定：paths 可能在 payload.paths 或直接在 payload 中
      const paths: string[] = payload.paths || payload
      if (!paths || paths.length === 0) return

      console.log('拖入的路径:', paths)

      // 异步处理导入，try-catch 包裹绝不打断 UI
      ;(async () => {
        isImporting.value = true
        errorMsg.value = ''
        try {
          const result = await invoke<string>('handle_drag_drop', { paths })
          showToast(`✓ ${result}`)
          await fetchMods()
        } catch (e: any) {
          errorMsg.value = `拖拽导入失败: ${e}`
          showToast(`✗ 拖拽导入失败`)
        } finally {
          isImporting.value = false
        }
      })()
    }
  })
})

onUnmounted(() => {
  window.removeEventListener('dragover', preventDefaultDrag)
  window.removeEventListener('drop', preventDefaultDrag)
  if (unlistenDragDrop) {
    unlistenDragDrop()
    unlistenDragDrop = null
  }
})

// ── 获取 game_dir ─────────────────────────────────────────────────────────────
async function getGameDir(): Promise<string> {
  const config = await loadConfig()
  if (!config.game_dir) throw new Error('未配置游戏目录，请重新运行配置向导')
  return config.game_dir
}

// ── 刷新 ──────────────────────────────────────────────────────────────────────
async function handleRefresh() {
  isRefreshing.value = true
  errorMsg.value = ''
  try {
    await fetchMods()
    showToast('列表已刷新')
  } finally {
    isRefreshing.value = false
  }
}

async function handleBackupVanillaSaves() {
  isSaveToolboxLoading.value = true
  errorMsg.value = ''
  try {
    const saveDir = config.value.save_dir
    if (!saveDir) {
      showToast('未配置游戏存档目录')
      return
    }
    await invoke<string>('backup_vanilla_saves', { saveDir })
    showBackupResult.value = true
  } catch (e: any) {
    errorMsg.value = `备份失败: ${e}`
    showToast(`备份失败: ${e}`)
  } finally {
    isSaveToolboxLoading.value = false
  }
}

async function handleSyncVanillaToModded() {
  isSaveToolboxLoading.value = true
  errorMsg.value = ''
  try {
    const saveDir = config.value.save_dir
    if (!saveDir) {
      showToast('未配置游戏存档目录')
      return
    }

    if (!config.value.has_auto_backed_up_saves) {
      await invoke<string>('backup_vanilla_saves', { saveDir })
      await setConfigField('has_auto_backed_up_saves', true)
    }

    await invoke('sync_vanilla_to_modded', { saveDir })
    showSyncResult.value = true
  } catch (e: any) {
    errorMsg.value = `同步失败: ${e}`
    showToast(`同步失败: ${e}`)
  } finally {
    isSaveToolboxLoading.value = false
  }
}

// ── 单个 ZIP 导入（含 UpdateRequired 处理）───────────────────────────────────
async function importSingleZip(zipPath: string): Promise<boolean> {
  const fileName = zipPath.split(/[\\/]/).pop() ?? zipPath
  importingFile.value = fileName

  // 先用 force=false 尝试导入
  const result = await invoke<string>('import_mod_to_library', {
    zipPath,
    force: false,
  })

  if (result === 'UpdateRequired') {
    const confirmed = window.confirm(
      `检测到该 Mod 已在库中：\n${fileName}\n\n是否覆盖更新？\n（点击"取消"可跳过此 Mod）`
    )
    if (!confirmed) return true // 用户选择跳过，继续下一个

    // 用户同意覆盖，用 force=true 重新导入
    const forceResult = await invoke<string>('import_mod_to_library', {
      zipPath,
      force: true,
    })
    if (forceResult === 'Success') {
      showToast(`✓ 已覆盖更新：${fileName}`)
    }
    return true
  }

  if (result === 'Success') {
    showToast(`✓ 已导入：${fileName}`)
  }

  return true
}

// ── 扫描 Mod ──────────────────────────────────────────────────────────────────
async function handleScanMods() {
  isScanning.value = true
  errorMsg.value = ''
  try {
    const config = await loadConfig()
    let downloadDir = config.download_dir

    if (!downloadDir) {
      const selected = await open({ directory: true, multiple: false, title: '选择 Mod 压缩包所在目录' })
      if (!selected || typeof selected !== 'string') return
      downloadDir = selected
      await saveConfig({ download_dir: downloadDir })
    }

    const zipPaths = await invoke<string[]>('scan_downloaded_mods', { downloadDir })
    if (zipPaths.length === 0) {
      showToast('未找到任何 .zip 文件')
      return
    }

    let imported = 0
    for (const zipPath of zipPaths) {
      const shouldContinue = await importSingleZip(zipPath)
      if (!shouldContinue) break
      imported++
    }

    await fetchMods()
    showToast(`扫描完成，共处理 ${imported} 个文件`)
  } catch (e) {
    errorMsg.value = `扫描失败: ${e}`
  } finally {
    isScanning.value = false
    importingFile.value = ''
  }
}

// ── 手动导入（多选批量）───────────────────────────────────────────────────────
async function handleManualImport() {
  isImporting.value = true
  errorMsg.value = ''
  try {
    const selected = await open({
      multiple: true,
      filters: [{ name: '压缩包', extensions: ['zip', '7z', 'rar', 'tar', 'gz', 'bz2', 'xz'] }],
      title: '选择要导入的 Mod 压缩包（可多选）',
    })
    if (!selected || !Array.isArray(selected) || selected.length === 0) return

    let successCount = 0
    let errorCount = 0

    for (let i = 0; i < selected.length; i++) {
      const zipPath = selected[i]
      const fileName = zipPath.split(/[\\/]/).pop() ?? zipPath
      importingFile.value = `导入中(${i + 1}/${selected.length}) ${fileName}`

      try {
        const result = await invoke<string>('import_mod_to_library', {
          zipPath,
          force: false,
        })

        if (result === 'UpdateRequired') {
          const confirmed = window.confirm(
            `检测到该 Mod 已在库中：\n${fileName}\n\n是否覆盖更新？\n（点击"取消"可跳过此 Mod）`
          )
          if (confirmed) {
            const forceResult = await invoke<string>('import_mod_to_library', {
              zipPath,
              force: true,
            })
            if (forceResult === 'Success') {
              showToast(`✓ 已覆盖更新：${fileName}`)
              successCount++
            }
          }
        } else if (result === 'Success') {
          showToast(`✓ 已导入：${fileName}`)
          successCount++
        }
      } catch (e: any) {
        showToast(`✗ ${fileName} 导入失败: ${e}`)
        errorCount++
      }
    }

    await fetchMods()
    if (selected.length > 1) {
      showToast(`批量导入完成：成功 ${successCount} 个，失败 ${errorCount} 个`)
    }
  } catch (e) {
    errorMsg.value = `导入失败: ${e}`
  } finally {
    isImporting.value = false
    importingFile.value = ''
  }
}

// ── 批量激活 ──────────────────────────────────────────────────────────────────
async function handleBatchActivate() {
  if (selectedCount.value === 0) return
  isBatchProcessing.value = true
  errorMsg.value = ''
  try {
    const gameDir = await getGameDir()
    const msg = await invoke<string>('activate_mods', {
      manifestIds: selectedManifestIds.value,
      gameDir,
    })
    clearSelection()
    await fetchMods()
    showToast(`✓ ${msg}`)
  } catch (e) {
    errorMsg.value = `激活失败: ${e}`
  } finally {
    isBatchProcessing.value = false
  }
}

// ── 批量卸载 ──────────────────────────────────────────────────────────────────
async function handleBatchDeactivate() {
  if (selectedCount.value === 0) return
  isBatchProcessing.value = true
  errorMsg.value = ''
  try {
    const gameDir = await getGameDir()
    const msg = await invoke<string>('deactivate_mods', {
      manifestIds: selectedManifestIds.value,
      gameDir,
    })
    clearSelection()
    await fetchMods()
    showToast(`✓ ${msg}`)
  } catch (e) {
    errorMsg.value = `卸载失败: ${e}`
  } finally {
    isBatchProcessing.value = false
  }
}

// ── 批量彻底删除 ──────────────────────────────────────────────────────────────
async function handleBatchPurge() {
  if (selectedCount.value === 0) return
  const confirmed = window.confirm(
    `确定要彻底删除选中的 ${selectedCount.value} 个 Mod 吗？\n\n此操作将删除 moddata 中的所有文件，且不可恢复！`
  )
  if (!confirmed) return

  isBatchProcessing.value = true
  errorMsg.value = ''
  try {
    const gameDir = await getGameDir()
    const msg = await invoke<string>('hard_delete_mods', {
      manifestIds: selectedManifestIds.value,
      gameDir,
    })
    clearSelection()
    await fetchMods()
    showToast(`✓ ${msg}`)
  } catch (e) {
    errorMsg.value = `彻底删除失败: ${e}`
  } finally {
    isBatchProcessing.value = false
  }
}

// ── 单体激活 / 卸载 ──────────────────────────────────────────────────────────
async function handleSingleToggle(mod: ModRecord) {
  singleProcessing.value = mod.manifest_id
  errorMsg.value = ''
  try {
    const gameDir = await getGameDir()
    if (mod.is_active) {
      const msg = await invoke<string>('deactivate_mods', {
        manifestIds: [mod.manifest_id],
        gameDir,
      })
      showToast(`✓ ${msg}`)
    } else {
      const msg = await invoke<string>('activate_mods', {
        manifestIds: [mod.manifest_id],
        gameDir,
      })
      showToast(`✓ ${msg}`)
    }
    await fetchMods()
  } catch (e) {
    errorMsg.value = `操作失败: ${e}`
  } finally {
    singleProcessing.value = null
  }
}
</script>

<template>
  <div class="h-screen flex flex-col bg-gray-950 text-gray-100 overflow-hidden relative">

    <!-- ── 拖拽遮罩 ───────────────────────────────────────────────────────── -->
    <Transition name="fade">
      <div
        v-if="isDragging"
        class="absolute inset-0 z-40 bg-gray-950/80 backdrop-blur-sm flex flex-col items-center justify-center border-4 border-dashed border-indigo-500/50 rounded-xl m-2 pointer-events-none"
      >
        <Package class="w-16 h-16 text-indigo-400 mb-4" />
        <p class="text-xl font-semibold text-indigo-300">释放以导入 Mod</p>
        <p class="text-sm text-gray-500 mt-2">支持 ZIP 压缩包、文件夹或散装文件</p>
      </div>
    </Transition>

    <!-- ── 顶部控制栏 ─────────────────────────────────────────────────────── -->
    <header class="shrink-0 flex items-center gap-3 px-6 py-4 border-b border-gray-800/60 glass">
      <div class="flex items-center gap-2 mr-auto">
        <Package class="w-5 h-5 text-indigo-400" />
        <span class="font-semibold text-white tracking-tight">Mod 管理器</span>
        <span class="text-xs text-gray-500 ml-1">{{ mods.length }} 个 Mod</span>
      </div>

      <Transition name="fade">
        <div
          v-if="importingFile"
          class="flex items-center gap-2 px-3 py-1.5 rounded-lg bg-indigo-900/40 border border-indigo-700/40 text-xs text-indigo-300"
        >
          <div class="w-3 h-3 border border-indigo-400 border-t-transparent rounded-full animate-spin" />
          <span class="max-w-48 truncate">{{ importingFile }}</span>
        </div>
      </Transition>

      <button
        @click="handleScanMods"
        :disabled="isScanning || isImporting || isBatchProcessing"
        class="flex items-center gap-2 px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 disabled:cursor-not-allowed text-white text-sm font-medium transition-all duration-200 active:scale-95 shadow-lg shadow-indigo-900/30"
      >
        <ScanLine v-if="!isScanning" class="w-4 h-4" />
        <div v-else class="w-4 h-4 border-2 border-white border-t-transparent rounded-full animate-spin" />
        扫描 Mod
      </button>

      <button
        @click="handleManualImport"
        :disabled="isScanning || isImporting || isBatchProcessing"
        class="flex items-center gap-2 px-4 py-2 rounded-lg bg-gray-700 hover:bg-gray-600 disabled:opacity-50 disabled:cursor-not-allowed text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
      >
        <FolderOpen class="w-4 h-4" />
        手动导入
      </button>

      <button
        @click="handleRefresh"
        :disabled="isRefreshing"
        class="p-2 rounded-lg bg-gray-800 hover:bg-gray-700 disabled:opacity-50 text-gray-400 hover:text-gray-200 transition-all duration-200 active:scale-95"
        title="刷新列表"
      >
        <RefreshCw class="w-4 h-4" :class="{ 'animate-spin': isRefreshing }" />
      </button>

      <button
        @click="showSaveToolbox = true"
        class="flex items-center gap-2 px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium transition-all duration-200 active:scale-95 shadow-lg shadow-indigo-900/30"
        title="存档工具箱"
      >
        <Wrench class="w-4 h-4" />
        存档工具箱
      </button>

      <button
        @click="showSettings = true"
        class="p-2 rounded-lg bg-gray-800 hover:bg-gray-700 text-gray-400 hover:text-gray-200 transition-all duration-200 active:scale-95"
        title="路径设置"
      >
        <Settings class="w-4 h-4" />
      </button>
    </header>

    <!-- ── 错误提示条 ─────────────────────────────────────────────────────── -->
    <Transition name="slide-up">
      <div
        v-if="errorMsg"
        class="shrink-0 flex items-center gap-3 px-6 py-3 bg-red-900/30 border-b border-red-800/40 text-sm text-red-300"
      >
        <AlertTriangle class="w-4 h-4 shrink-0" />
        <span class="flex-1 truncate">{{ errorMsg }}</span>
        <button @click="errorMsg = ''" class="text-red-400 hover:text-red-200 text-xs">关闭</button>
      </div>
    </Transition>

    <!-- ── 主体列表区 ─────────────────────────────────────────────────────── -->
    <main class="flex-1 overflow-y-auto px-6 py-4">

      <!-- 列表头 -->
      <div class="flex items-center gap-4 px-4 py-2 mb-2 text-xs text-gray-500 uppercase tracking-wider">
        <div class="w-5 flex items-center justify-center">
          <input
            type="checkbox"
            :checked="allSelected"
            @change="toggleSelectAll"
            class="w-3.5 h-3.5 rounded accent-indigo-500 cursor-pointer"
          />
        </div>
        <span class="flex-1">Mod 名称</span>
        <span class="w-20 text-center hidden sm:block">版本</span>
        <span class="w-24 text-center">状态</span>
        <span class="w-6" />
      </div>

      <!-- Mod 列表 -->
      <TransitionGroup name="slide-up" tag="div" class="space-y-2">
        <div
          v-for="mod in mods"
          :key="mod.manifest_id"
          class="rounded-xl border overflow-hidden transition-colors duration-200"
          :class="selectedIds.has(mod.manifest_id)
            ? 'bg-indigo-900/20 border-indigo-600/40'
            : 'bg-gray-900/60 border-gray-800/60'"
        >
          <!-- ── 卡片主行 ── -->
          <div class="flex items-center gap-4 px-4 py-3.5">

            <!-- Checkbox -->
            <div class="w-5 flex items-center justify-center shrink-0" @click.stop>
              <input
                type="checkbox"
                :checked="selectedIds.has(mod.manifest_id)"
                @change="toggleSelect(mod.manifest_id)"
                class="w-3.5 h-3.5 rounded accent-indigo-500 cursor-pointer"
              />
            </div>

            <!-- 卡片主体（点击展开/收起） -->
            <div
              class="flex flex-1 items-center gap-4 cursor-pointer group min-w-0"
              @click="toggleExpand(mod.manifest_id)"
            >
              <!-- Mod 信息 -->
              <div class="flex-1 min-w-0">
                <span class="font-medium text-white text-sm truncate block">{{ mod.name }}</span>
                <p class="text-xs text-gray-500 mt-0.5 truncate">
                  {{ mod.description || mod.folder_name }}
                </p>
              </div>

              <!-- 版本 -->
              <span class="w-20 text-center text-xs text-gray-400 font-mono hidden sm:block shrink-0">
                {{ mod.version || '—' }}
              </span>

              <!-- 状态徽章（动态 is_active） -->
              <div class="w-24 flex justify-center shrink-0">
                <span
                  class="inline-flex items-center gap-1 px-2.5 py-1 rounded-full text-xs font-medium"
                  :class="mod.is_active
                    ? 'bg-emerald-900/40 text-emerald-400 border border-emerald-700/40'
                    : 'bg-gray-800/60 text-gray-500 border border-gray-700/40'"
                >
                  <CheckCircle2 v-if="mod.is_active" class="w-3 h-3" />
                  <Clock v-else class="w-3 h-3" />
                  {{ mod.is_active ? '已激活' : '未激活' }}
                </span>
              </div>

              <!-- 展开三角 -->
              <div class="w-6 flex justify-center shrink-0">
                <ChevronDown
                  class="w-4 h-4 text-gray-500 group-hover:text-gray-300 transition-all duration-300"
                  :class="expandedMods.has(mod.manifest_id) ? 'rotate-180 text-indigo-400' : ''"
                />
              </div>
            </div>
          </div>

          <!-- ── 折叠面板内容 ── -->
          <Transition name="accordion">
            <div v-if="expandedMods.has(mod.manifest_id)">
              <div class="overflow-hidden">
                <div class="border-t border-gray-700/40">

                  <!-- ① 基础信息 + 标签区 -->
                  <div class="flex items-start justify-between gap-4 px-5 pt-3.5 pb-3">
                    <!-- 左：作者 / 版本 / ID -->
                    <div class="space-y-1 min-w-0">
                      <p class="text-xs text-gray-400">
                        <span class="text-gray-600">作者</span>
                        <span class="ml-2 text-gray-300">{{ mod.author || '未知' }}</span>
                      </p>
                      <p class="text-xs text-gray-400">
                        <span class="text-gray-600">版本</span>
                        <span class="ml-2 text-gray-300 font-mono">{{ mod.version || '未知' }}</span>
                      </p>
                      <p class="text-xs text-gray-400">
                        <span class="text-gray-600">ID</span>
                        <span class="ml-2 text-gray-300 font-mono">{{ mod.manifest_id }}</span>
                      </p>
                    </div>

                    <!-- 右：标签 -->
                    <div class="flex flex-wrap gap-1.5 justify-end shrink-0">
                      <span
                        v-if="mod.has_dll"
                        class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium bg-violet-900/50 text-violet-300 border border-violet-700/50"
                      >
                        代码修改
                      </span>
                      <span
                        v-if="mod.has_pck"
                        class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium bg-blue-900/50 text-blue-300 border border-blue-700/50"
                      >
                        资源包修改
                      </span>
                      <span
                        v-if="mod.affects_gameplay"
                        class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium bg-amber-900/50 text-amber-300 border border-amber-700/50"
                      >
                        ⚠ 平衡改变
                      </span>
                    </div>
                  </div>

                  <!-- ② 简介区 -->
                  <div v-if="mod.description" class="px-5 pb-3">
                    <div class="flex items-start justify-between gap-3">
                      <p
                        class="text-xs text-gray-400 leading-relaxed flex-1"
                        :class="showTranslation.get(mod.manifest_id) ? 'text-gray-300' : ''"
                      >
                        {{ showTranslation.get(mod.manifest_id) ? translationCache.get(mod.manifest_id) : mod.description }}
                      </p>
                      <button
                        v-if="mod.description.length >= 5"
                        @click.stop="showTranslation.get(mod.manifest_id) ? toggleShowTranslation(mod) : translateDescription(mod)"
                        :disabled="isTranslating.get(mod.manifest_id)"
                        class="shrink-0 inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs font-medium transition-all duration-200 active:scale-95 disabled:opacity-50 disabled:cursor-not-allowed whitespace-nowrap mt-0.5"
                        :class="showTranslation.get(mod.manifest_id)
                          ? 'bg-gray-700/70 hover:bg-gray-600 text-gray-200'
                          : 'bg-indigo-600/90 hover:bg-indigo-500 text-white shadow-sm shadow-indigo-900/30'"
                      >
                        <div
                          v-if="isTranslating.get(mod.manifest_id)"
                          class="w-3 h-3 border border-current border-t-transparent rounded-full animate-spin"
                        />
                        <Languages v-else class="w-3.5 h-3.5" />
                        <span v-if="isTranslating.get(mod.manifest_id)">翻译中</span>
                        <span v-else-if="showTranslation.get(mod.manifest_id)">显示原文</span>
                        <span v-else>翻译</span>
                      </button>
                    </div>
                  </div>

                  <!-- ③ 操作区 -->
                  <div class="flex items-center gap-2 px-5 pb-3.5">
                    <button
                      @click.stop="handleSingleToggle(mod)"
                      :disabled="singleProcessing === mod.manifest_id || isBatchProcessing"
                      class="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-all duration-200 active:scale-95 disabled:opacity-50 disabled:cursor-not-allowed"
                      :class="mod.is_active
                        ? 'bg-gray-700/80 hover:bg-gray-600 text-gray-200'
                        : 'bg-emerald-700/70 hover:bg-emerald-600 text-emerald-100'"
                    >
                      <div
                        v-if="singleProcessing === mod.manifest_id"
                        class="w-3 h-3 border border-current border-t-transparent rounded-full animate-spin"
                      />
                      <ToggleLeft v-else-if="mod.is_active" class="w-3.5 h-3.5" />
                      <ToggleRight v-else class="w-3.5 h-3.5" />
                      {{ mod.is_active ? '卸载' : '激活' }}
                    </button>
                  </div>

                </div>
              </div>
            </div>
          </Transition>

        </div>
      </TransitionGroup>

      <!-- 空状态 -->
      <div v-if="mods.length === 0 && !isRefreshing" class="flex flex-col items-center justify-center py-24 text-gray-600">
        <Package class="w-12 h-12 mb-4 opacity-30" />
        <p class="text-sm">暂无 Mod，点击「扫描 Mod」开始导入</p>
      </div>

      <!-- 加载中 -->
      <div v-if="isRefreshing && mods.length === 0" class="flex justify-center py-16">
        <div class="w-6 h-6 border-2 border-indigo-500 border-t-transparent rounded-full animate-spin" />
      </div>
    </main>

    <!-- ── Toast 提示 ─────────────────────────────────────────────────────── -->
    <Transition name="slide-up">
      <div
        v-if="toastMsg"
        class="fixed bottom-24 left-1/2 -translate-x-1/2 z-50 px-4 py-2.5 rounded-xl glass text-sm text-gray-200 shadow-xl pointer-events-none"
      >
        {{ toastMsg }}
      </div>
    </Transition>

    <!-- ── 底部悬浮操作栏 ─────────────────────────────────────────────────── -->
    <Transition name="slide-up">
      <div
        v-if="selectedCount > 0"
        class="fixed bottom-6 left-1/2 -translate-x-1/2 z-50"
      >
        <div class="glass rounded-2xl px-5 py-3 flex items-center gap-4 shadow-2xl shadow-black/50">
          <div class="flex items-center gap-2 pr-4 border-r border-gray-700/60">
            <span class="text-sm text-gray-300">已选</span>
            <span class="w-6 h-6 rounded-full bg-indigo-600 text-white text-xs font-bold flex items-center justify-center">
              {{ selectedCount }}
            </span>
            <button @click="clearSelection" class="text-xs text-gray-500 hover:text-gray-300 transition-colors ml-1">
              取消
            </button>
          </div>

          <button
            @click="handleBatchActivate"
            :disabled="isBatchProcessing"
            class="flex items-center gap-2 px-3 py-1.5 rounded-lg bg-emerald-700/80 hover:bg-emerald-600 disabled:opacity-50 disabled:cursor-not-allowed text-emerald-100 text-sm font-medium transition-all duration-200 active:scale-95"
          >
            <div v-if="isBatchProcessing" class="w-4 h-4 border-2 border-emerald-300 border-t-transparent rounded-full animate-spin" />
            <Zap v-else class="w-4 h-4" />
            立刻激活
          </button>

          <button
            @click="handleBatchDeactivate"
            :disabled="isBatchProcessing"
            class="flex items-center gap-2 px-3 py-1.5 rounded-lg bg-gray-700/80 hover:bg-gray-600 disabled:opacity-50 disabled:cursor-not-allowed text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
          >
            <Trash2 class="w-4 h-4" />
            取消激活
          </button>

          <button
            @click="handleBatchPurge"
            :disabled="isBatchProcessing"
            class="flex items-center gap-2 px-3 py-1.5 rounded-lg bg-red-900/60 hover:bg-red-800 disabled:opacity-50 disabled:cursor-not-allowed text-red-300 text-sm font-medium transition-all duration-200 active:scale-95"
          >
            <Flame class="w-4 h-4" />
            彻底删除
          </button>
        </div>
      </div>
    </Transition>

    <!-- ── 设置模态框 ─────────────────────────────────────────────────────── -->
    <SettingsModal
      v-if="showSettings"
      @close="showSettings = false"
    />

    <!-- ── 存档工具箱弹窗 ─────────────────────────────────────────────────── -->
    <Transition name="fade">
      <div
        v-if="showSaveToolbox"
        class="fixed inset-0 z-50 bg-black/60 backdrop-blur-sm flex items-center justify-center p-4"
        @click.self="showSaveToolbox = false"
      >
        <div class="glass rounded-2xl w-full max-w-sm p-6 shadow-2xl">
          <div class="flex items-center justify-between mb-5">
            <div class="flex items-center gap-2">
              <Wrench class="w-5 h-5 text-indigo-400" />
              <h2 class="text-base font-semibold text-white">存档工具箱</h2>
            </div>
            <button
              @click="showSaveToolbox = false"
              class="p-1.5 rounded-lg text-gray-400 hover:text-white hover:bg-gray-700/60 transition-all duration-200"
            >
              <X class="w-4 h-4" />
            </button>
          </div>

          <div class="space-y-3">
            <button
              @click="handleSyncVanillaToModded"
              :disabled="isSaveToolboxLoading"
              class="w-full flex flex-col items-start gap-1 p-4 rounded-xl bg-emerald-900/30 border border-emerald-700/40 hover:bg-emerald-900/50 disabled:opacity-50 disabled:cursor-not-allowed transition-all duration-200 text-left"
            >
              <div class="flex items-center gap-2">
                <ArrowRightLeft class="w-4 h-4 text-emerald-400" />
                <span class="text-sm font-medium text-emerald-100">修复导入 Mod 后角色卡牌进度丢失</span>
              </div>
              <span class="text-xs text-emerald-200/60 ml-6">会将原版存档进度覆盖到 Mod 存档，修复后请存档1，存档2来回切换一下，以刷新存档状态，如无效果，请关闭游戏再运行一次此命令。</span>
            </button>

            <button
              @click="handleBackupVanillaSaves"
              :disabled="isSaveToolboxLoading"
              class="w-full flex flex-col items-start gap-1 p-4 rounded-xl bg-gray-800/60 border border-gray-700/50 hover:bg-gray-800/80 disabled:opacity-50 disabled:cursor-not-allowed transition-all duration-200 text-left"
            >
              <div class="flex items-center gap-2">
                <Save class="w-4 h-4 text-indigo-400" />
                <span class="text-sm font-medium text-gray-200">备份原版存档</span>
              </div>
                <span class="text-xs text-gray-500 ml-6">备份原版存档到存档目录下</span>
            </button>
          </div>
        </div>
      </div>
    </Transition>

    <!-- ── 同步修复完成弹窗 ───────────────────────────────────────────────── -->
    <Transition name="fade">
      <div
        v-if="showSyncResult"
        class="fixed inset-0 z-[60] bg-black/60 backdrop-blur-sm flex items-center justify-center p-4"
        @click.self="showSyncResult = false"
      >
        <div class="glass rounded-2xl w-full max-w-sm p-6 shadow-2xl text-center">
          <div class="w-12 h-12 rounded-full bg-emerald-900/40 border border-emerald-700/40 flex items-center justify-center mx-auto mb-4">
            <CheckCircle2 class="w-6 h-6 text-emerald-400" />
          </div>
          <h2 class="text-base font-semibold text-white mb-2">修复完成</h2>
          <p class="text-sm text-gray-400 mb-6">原版存档已成功同步</p>
          <button
            @click="showSyncResult = false"
            class="w-full px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium transition-all duration-200 active:scale-95"
          >
            确定
          </button>
        </div>
      </div>
    </Transition>

    <!-- ── 备份完成弹窗 ───────────────────────────────────────────────────── -->
    <Transition name="fade">
      <div
        v-if="showBackupResult"
        class="fixed inset-0 z-[60] bg-black/60 backdrop-blur-sm flex items-center justify-center p-4"
        @click.self="showBackupResult = false"
      >
        <div class="glass rounded-2xl w-full max-w-sm p-6 shadow-2xl text-center">
          <div class="w-12 h-12 rounded-full bg-indigo-900/40 border border-indigo-700/40 flex items-center justify-center mx-auto mb-4">
            <Save class="w-6 h-6 text-indigo-400" />
          </div>
          <h2 class="text-base font-semibold text-white mb-2">备份成功</h2>
          <p class="text-sm text-gray-400 mb-6">原版存档已成功打包备份！</p>
          <div class="flex items-center gap-3">
            <button
              @click="showBackupResult = false"
              class="flex-1 px-4 py-2 rounded-lg bg-gray-700/60 hover:bg-gray-700 text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
            >
              确定
            </button>
            <button
              @click="openSaveDir"
              class="flex-1 flex items-center justify-center gap-1.5 px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium transition-all duration-200 active:scale-95"
            >
              <FolderSearch class="w-4 h-4" />
              打开存档位置
            </button>
          </div>
        </div>
      </div>
    </Transition>

  </div>
</template>
