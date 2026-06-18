<script setup lang="ts">
import { ref, reactive, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { useConfig, saveConfig, resetConfig, type AppConfig, type ConfigKey } from '../utils/config'
import { X, FolderOpen, FolderDot, Gamepad2, Archive, AlertCircle, Save, Loader2, Trash2, AlertTriangle, ExternalLink } from 'lucide-vue-next'

async function openDir(key: ConfigKey) {
  const path = draftConfig[key] as string
  if (!path) return
  try {
    await invoke('open_in_explorer', { path })
  } catch (e) {
    console.error('[SettingsModal] 打开目录失败:', e)
  }
}

const emit = defineEmits<{ close: [] }>()

// ── 真实配置（只用于初始化草稿）────────────────────────────────────────────
const { config, error } = useConfig()

// ── 草稿状态（用户操作的本地副本）──────────────────────────────────────────
const draftConfig = reactive<AppConfig>({
  game_dir: '',
  mod_dir: '',
  save_dir: '',
  download_dir: '',
  has_auto_backed_up_saves: false,
})

// 当真实 config 加载完成后，将其值深拷贝到草稿
// watch 会在 config.value 首次有值时触发一次
watch(
  config,
  (val) => {
    draftConfig.game_dir = val.game_dir
    draftConfig.mod_dir = val.mod_dir
    draftConfig.save_dir = val.save_dir
    draftConfig.download_dir = val.download_dir
  },
  { immediate: true, deep: true }
)

// ── 设置项定义 ────────────────────────────────────────────────────────────────
const settingItems: {
  key: ConfigKey
  label: string
  hint: string
  icon: typeof FolderDot
}[] = [
  {
    key: 'download_dir',
    label: 'Mod 下载 / 扫描目录',
    hint: '存放下载的 Mod 的文件夹，点击「扫描 Mod」时将自动从此处读取，如无整理mod习惯，手动导入mod也可',
    icon: Archive,
  },
  {
    key: 'game_dir',
    label: '游戏本体目录',
    hint: '《杀戮尖塔2》的安装目录，如无必要，请不要修改，可能导致软件发生错误',
    icon: Gamepad2,
  },
  {
    key: 'save_dir',
    label: '游戏存档目录',
    hint: '如你有多个 Steam 账号登录在此电脑，请选择一个，并且指定到包含数字 ID 的具体文件夹（如 …/steam/76561198xxxxxxx）',
    icon: FolderDot,
  },
]

// ── 修改目录（只更新草稿，不持久化）────────────────────────────────────────
const pickingKey = ref<ConfigKey | null>(null)

async function pickDir(key: ConfigKey) {
  pickingKey.value = key
  try {
    let defaultPath: string | undefined
    if (key === 'save_dir') {
      defaultPath = await invoke<string>('get_base_steam_save_dir').catch(() => '')
    }
    const selected = await open({
      directory: true,
      multiple: false,
      title: `选择${settingItems.find(i => i.key === key)?.label ?? '目录'}`,
      defaultPath: defaultPath || undefined,
    })
    if (selected && typeof selected === 'string') {
      // 只更新草稿，不调用 saveConfig
      ;(draftConfig as Record<ConfigKey, AppConfig[ConfigKey]>)[key] = selected
    }
  } finally {
    pickingKey.value = null
  }
}

// ── 保存设置 ──────────────────────────────────────────────────────────────────
const isSaving = ref(false)
const isResetting = ref(false)
const toastMsg = ref('')
let toastTimer: ReturnType<typeof setTimeout> | null = null

function showToast(msg: string) {
  toastMsg.value = msg
  if (toastTimer) clearTimeout(toastTimer)
  toastTimer = setTimeout(() => {
    toastMsg.value = ''
    emit('close')
  }, 1500)
}

async function handleSave() {
  isSaving.value = true
  try {
    await saveConfig({ ...draftConfig })
    showToast('✓ 设置已保存')
  } catch (e) {
    console.error('[SettingsModal] 保存失败:', e)
  } finally {
    isSaving.value = false
  }
}

async function handleFactoryReset() {
  const confirmed = window.confirm('是否确认删除，该选项会删除一切数据包括已经激活的mod！')
  if (!confirmed) return

  isResetting.value = true
  try {
    await invoke('factory_reset', { gameDir: config.value.game_dir })
    await resetConfig()
    window.location.reload()
  } catch (e) {
    console.error('[SettingsModal] 恢复出厂设置失败:', e)
    showToast('恢复出厂设置失败，请重试')
    isResetting.value = false
  }
}

// ── 取消（丢弃草稿）──────────────────────────────────────────────────────────
function handleCancel() {
  emit('close')
}

// ── 点击遮罩关闭 ──────────────────────────────────────────────────────────────
function onOverlayClick(e: MouseEvent) {
  if (e.target === e.currentTarget) handleCancel()
}
</script>

<template>
  <!-- 全屏遮罩 -->
  <div
    class="fixed inset-0 bg-black/60 backdrop-blur-sm z-50 flex items-center justify-center p-4"
    @click="onOverlayClick"
  >
    <!-- 模态框 -->
    <div class="glass rounded-2xl w-full max-w-lg shadow-2xl shadow-black/60 overflow-hidden flex flex-col max-h-[90vh]">

      <!-- 标题栏 -->
      <div class="shrink-0 flex items-center justify-between px-6 py-4 border-b border-gray-700/50">
        <div class="flex items-center gap-2">
          <FolderOpen class="w-5 h-5 text-indigo-400" />
          <h2 class="text-base font-semibold text-white">路径设置</h2>
        </div>
        <button
          @click="handleCancel"
          class="p-1.5 rounded-lg text-gray-400 hover:text-white hover:bg-gray-700/60 transition-all duration-200"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <!-- 错误提示 -->
      <Transition name="slide-up">
        <div
          v-if="error"
          class="shrink-0 flex items-center gap-2 mx-6 mt-4 px-3 py-2 rounded-lg bg-red-900/30 border border-red-700/40 text-xs text-red-300"
        >
          <AlertCircle class="w-3.5 h-3.5 shrink-0" />
          {{ error }}
        </div>
      </Transition>

      <!-- 设置项列表（可滚动） -->
      <div class="flex-1 overflow-y-auto px-6 py-4 space-y-4">
        <div
          v-for="item in settingItems"
          :key="item.key"
          class="rounded-xl bg-gray-800/40 border border-gray-700/40 p-4 transition-colors duration-200 hover:border-gray-600/50"
        >
          <!-- 标题行 -->
          <div class="flex items-start justify-between gap-3">
            <div class="flex items-center gap-2 min-w-0">
              <component :is="item.icon" class="w-4 h-4 text-indigo-400 shrink-0" />
              <span class="text-sm font-medium text-white">{{ item.label }}</span>
            </div>
            <div class="shrink-0 flex items-center gap-2">
              <button
                @click="openDir(item.key)"
                :disabled="isSaving || isResetting || !draftConfig[item.key]"
                class="flex items-center gap-1.5 px-3 py-1.5 rounded-lg border border-gray-600/60 hover:border-gray-500/80 hover:bg-gray-700/40 disabled:opacity-50 disabled:cursor-not-allowed text-gray-400 hover:text-gray-200 text-xs font-medium transition-all duration-200 active:scale-95"
                title="在资源管理器中打开"
              >
                <ExternalLink class="w-3 h-3" />
                打开目录
              </button>
              <button
                @click="pickDir(item.key)"
                :disabled="isSaving || isResetting || pickingKey === item.key"
                class="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-gray-700/80 hover:bg-gray-600 disabled:opacity-50 disabled:cursor-not-allowed text-gray-200 text-xs font-medium transition-all duration-200 active:scale-95"
              >
                <div
                  v-if="pickingKey === item.key"
                  class="w-3 h-3 border border-gray-300 border-t-transparent rounded-full animate-spin"
                />
                <FolderOpen v-else class="w-3 h-3" />
                修改目录
              </button>
            </div>
          </div>

          <!-- 草稿路径（绑定到 draftConfig） -->
          <div class="mt-2.5 ml-6">
            <p
              class="text-xs font-mono truncate transition-colors duration-200"
              :class="draftConfig[item.key] ? 'text-gray-300' : 'text-gray-600 italic'"
            >
              {{ draftConfig[item.key] || '未设置' }}
            </p>
            <!-- 若草稿与真实值不同，显示"已修改"标记 -->
            <span
              v-if="draftConfig[item.key] !== config[item.key]"
              class="inline-block mt-1 text-xs text-amber-400/80"
            >
              ● 已修改（未保存）
            </span>
            <p class="text-xs text-gray-600 mt-1 leading-relaxed">{{ item.hint }}</p>
          </div>
        </div>

        <!-- 重新初始化（与其他设置项同级） -->
        <div class="rounded-xl bg-red-900/20 border border-red-700/40 p-4 transition-colors duration-200 hover:border-red-600/50">
          <div class="flex items-start justify-between gap-3">
            <div class="flex items-center gap-2 min-w-0">
              <AlertTriangle class="w-4 h-4 text-red-400 shrink-0" />
              <span class="text-sm font-medium text-white">重新初始化</span>
            </div>
            <button
              @click="handleFactoryReset"
              :disabled="isResetting || isSaving"
              class="shrink-0 flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-red-600/90 hover:bg-red-500 disabled:opacity-50 disabled:cursor-not-allowed text-white text-xs font-medium transition-all duration-200 active:scale-95 shadow-sm shadow-red-900/30"
            >
              <Loader2 v-if="isResetting" class="w-3.5 h-3.5 animate-spin" />
              <Trash2 v-else class="w-3.5 h-3.5" />
              {{ isResetting ? '清理中...' : '恢复出厂设置' }}
            </button>
          </div>
          <div class="mt-2.5 ml-6">
            <p class="text-xs text-red-200/70 leading-relaxed">
              删除所有本地数据、备份文件以及已安装到游戏中的 Mod，恢复到首次打开时的状态。
            </p>
          </div>
        </div>
      </div>

      <!-- Toast 提示（内嵌在模态框中） -->
      <Transition name="slide-up">
        <div
          v-if="toastMsg"
          class="shrink-0 mx-6 mb-2 px-4 py-2.5 rounded-xl bg-emerald-900/40 border border-emerald-700/40 text-sm text-emerald-300 text-center"
        >
          {{ toastMsg }}
        </div>
      </Transition>

      <!-- 底部操作区 -->
      <div class="shrink-0 px-6 py-4 border-t border-gray-700/50 flex items-center justify-end gap-3">
        <!-- 取消按钮 -->
        <button
          @click="handleCancel"
          :disabled="isSaving || isResetting"
          class="px-4 py-2 rounded-lg bg-gray-700/60 hover:bg-gray-700 disabled:opacity-50 disabled:cursor-not-allowed text-gray-400 hover:text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
        >
          取消
        </button>

        <!-- 保存设置按钮 -->
        <button
          @click="handleSave"
          :disabled="isSaving || isResetting"
          class="flex items-center gap-2 px-5 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 disabled:cursor-not-allowed text-white text-sm font-medium transition-all duration-200 active:scale-95 shadow-lg shadow-indigo-900/30"
        >
          <Loader2 v-if="isSaving" class="w-4 h-4 animate-spin" />
          <Save v-else class="w-4 h-4" />
          保存设置
        </button>
      </div>

    </div>
  </div>
</template>
