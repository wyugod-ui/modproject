<script setup lang="ts">
import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import { saveConfig } from '../utils/config'
import { FolderSearch, CheckCircle, AlertCircle, ChevronRight, Loader2, UserCircle2, RefreshCw } from 'lucide-vue-next'

const emit = defineEmits<{ done: [] }>()

// ── 步骤状态 ──────────────────────────────────────────────────────────────────
const currentStep = ref(0) // 0 = 游戏目录, 1 = 存档目录

// ── 步骤一：游戏目录 ──────────────────────────────────────────────────────────
const gameDir = ref('')
const modDir = ref('')
const gameScanState = ref<'idle' | 'scanning' | 'found' | 'not_found'>('idle')
const gameScanError = ref('')

async function scanGameDir() {
  gameScanState.value = 'scanning'
  gameScanError.value = ''
  try {
    const result = await invoke<string | null>('scan_game_dir')
    if (result) {
      gameDir.value = result
      gameScanState.value = 'found'
    } else {
      gameScanState.value = 'not_found'
    }
  } catch (e) {
    gameScanState.value = 'not_found'
    gameScanError.value = String(e)
  }
}

async function pickGameDir() {
  const selected = await open({ directory: true, multiple: false, title: '选择游戏目录' })
  if (selected && typeof selected === 'string') {
    gameDir.value = selected
    gameScanState.value = 'found'
  }
}

async function confirmGameDir() {
  try {
    const result = await invoke<string>('check_or_create_mod_dir', { gameDir: gameDir.value })
    modDir.value = result
    await saveConfig({ game_dir: gameDir.value, mod_dir: modDir.value })
    currentStep.value = 1
  } catch (e) {
    gameScanError.value = `创建 mods 目录失败: ${e}`
  }
}

// ── 步骤二：存档目录 ──────────────────────────────────────────────────────────
const saveDir = ref('')
const saveDirs = ref<string[]>([])
const saveScanState = ref<'idle' | 'scanning' | 'done'>('idle')
const showSavePicker = ref(false)
const saveScanError = ref('')

function steamIdFromPath(dir: string): string {
  return dir.replace(/\\/g, '/').split('/').filter(Boolean).pop() ?? dir
}

async function scanSaveDir() {
  saveScanState.value = 'scanning'
  saveScanError.value = ''
  showSavePicker.value = false
  try {
    const result = await invoke<string[]>('scan_save_dir')
    saveDirs.value = result
    if (result.length === 1) {
      saveDir.value = result[0]
      await confirmSaveDir()
    } else if (result.length === 0) {
      // 未检测到存档，提示用户手动选择或跳过
    } else {
      showSavePicker.value = true
    }
    saveScanState.value = 'done'
  } catch (e) {
    saveScanState.value = 'done'
    saveScanError.value = String(e)
    console.error(e)
  }
}

async function pickSaveDir() {
  const baseSteamDir = await invoke<string>('get_base_steam_save_dir').catch(() => '')
  const selected = await open({
    directory: true,
    multiple: false,
    title: '选择存档目录',
    defaultPath: baseSteamDir || undefined,
  })
  if (selected && typeof selected === 'string') {
    saveDir.value = selected
    showSavePicker.value = false
  }
}

function selectSaveDir(dir: string) {
  saveDir.value = dir
  showSavePicker.value = false
}

async function skipSaveDir() {
  saveDir.value = ''
  await confirmSaveDir()
}

async function confirmSaveDir() {
  await saveConfig({ save_dir: saveDir.value })
  emit('done')
}
</script>

<template>
  <div class="h-full flex items-center justify-center bg-gray-950 relative overflow-hidden">
    <!-- 背景光晕 -->
    <div class="absolute inset-0 pointer-events-none">
      <div class="absolute top-1/4 left-1/3 w-96 h-96 bg-indigo-600/10 rounded-full blur-3xl" />
      <div class="absolute bottom-1/4 right-1/3 w-80 h-80 bg-violet-600/10 rounded-full blur-3xl" />
    </div>

    <!-- 主卡片 -->
    <div class="glass rounded-2xl w-full max-w-lg mx-4 p-8 relative z-10 shadow-2xl">
      <!-- 标题 -->
      <div class="mb-8 text-center">
        <h1 class="text-2xl font-bold text-white tracking-tight">杀戮尖塔 Mod 管理器</h1>
        <p class="text-gray-400 text-sm mt-1">首次启动配置向导</p>
      </div>

      <!-- 步骤条 -->
      <div class="flex items-center mb-8">
        <div
          v-for="(label, i) in ['游戏目录', '存档目录']"
          :key="i"
          class="flex items-center flex-1"
        >
          <div class="flex items-center gap-2">
            <div
              class="w-7 h-7 rounded-full flex items-center justify-center text-xs font-bold transition-all duration-300"
              :class="i < currentStep
                ? 'bg-indigo-500 text-white'
                : i === currentStep
                  ? 'bg-indigo-600 text-white ring-2 ring-indigo-400/50'
                  : 'bg-gray-700 text-gray-400'"
            >
              <CheckCircle v-if="i < currentStep" class="w-4 h-4" />
              <span v-else>{{ i + 1 }}</span>
            </div>
            <span
              class="text-sm transition-colors duration-300"
              :class="i === currentStep ? 'text-white font-medium' : 'text-gray-500'"
            >{{ label }}</span>
          </div>
          <div
            v-if="i < 1"
            class="flex-1 h-px mx-3 transition-colors duration-500"
            :class="currentStep > i ? 'bg-indigo-500' : 'bg-gray-700'"
          />
        </div>
      </div>

      <!-- ── 步骤一：游戏目录 ── -->
      <Transition name="fade" mode="out-in">
        <div v-if="currentStep === 0" key="step0" class="space-y-4">
          <div class="flex items-start gap-3 p-4 rounded-xl bg-gray-800/50 border border-gray-700/50">
            <FolderSearch class="w-5 h-5 text-indigo-400 mt-0.5 shrink-0" />
            <div>
              <p class="text-sm text-gray-300 font-medium">自动扫描游戏目录</p>
              <p class="text-xs text-gray-500 mt-0.5">将在常见 Steam 安装路径中快速查找《杀戮尖塔2》</p>
            </div>
          </div>

          <!-- 扫描结果 -->
          <Transition name="slide-up">
            <div v-if="gameScanState === 'found'" class="flex items-center gap-2 p-3 rounded-lg bg-emerald-900/30 border border-emerald-700/40">
              <CheckCircle class="w-4 h-4 text-emerald-400 shrink-0" />
              <span class="text-sm text-emerald-300 truncate font-mono">{{ gameDir }}</span>
            </div>
          </Transition>

          <Transition name="slide-up">
            <div v-if="gameScanState === 'not_found'" class="flex items-center gap-2 p-3 rounded-lg bg-red-900/30 border border-red-700/40">
              <AlertCircle class="w-4 h-4 text-red-400 shrink-0" />
              <span class="text-sm text-red-300">未找到游戏目录，请手动选择</span>
            </div>
          </Transition>

          <Transition name="slide-up">
            <div v-if="gameScanError" class="text-xs text-red-400 px-1">{{ gameScanError }}</div>
          </Transition>

          <!-- 操作按钮 -->
          <div class="flex gap-3 pt-2">
            <button
              v-if="gameScanState === 'idle' || gameScanState === 'not_found' || gameScanState === 'scanning'"
              @click="scanGameDir"
              :disabled="gameScanState === 'scanning'"
              class="flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 disabled:cursor-not-allowed text-white text-sm font-medium transition-all duration-200 active:scale-95"
            >
              <Loader2 v-if="gameScanState === 'scanning'" class="w-4 h-4 animate-spin" />
              <FolderSearch v-else class="w-4 h-4" />
              {{ gameScanState === 'scanning' ? '扫描中...' : '自动扫描' }}
            </button>

            <button
              v-if="gameScanState === 'not_found' || gameScanState === 'found'"
              @click="pickGameDir"
              class="flex items-center gap-2 px-4 py-2.5 rounded-lg bg-gray-700 hover:bg-gray-600 text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
            >
              <FolderOpen class="w-4 h-4" />
              手动选择
            </button>

            <button
              v-if="gameScanState === 'found'"
              @click="confirmGameDir"
              class="flex items-center gap-2 px-4 py-2.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-sm font-medium transition-all duration-200 active:scale-95"
            >
              确认
              <ChevronRight class="w-4 h-4" />
            </button>
          </div>
        </div>
      </Transition>

      <!-- ── 步骤二：存档目录 ── -->
      <Transition name="fade" mode="out-in">
        <div v-if="currentStep === 1" key="step1" class="space-y-4">
          <div class="flex items-start gap-3 p-4 rounded-xl bg-gray-800/50 border border-gray-700/50">
            <FolderSearch class="w-5 h-5 text-indigo-400 mt-0.5 shrink-0" />
            <div>
              <p class="text-sm text-gray-300 font-medium">扫描存档目录</p>
              <p class="text-xs text-gray-500 mt-0.5">将在 AppData 中查找《杀戮尖塔2》的存档文件夹</p>
            </div>
          </div>

          <!-- 多个 Steam 账号选择 -->
          <Transition name="slide-up">
            <div v-if="showSavePicker" class="rounded-xl bg-gray-800/60 border border-gray-700/50 overflow-hidden">
              <p class="text-xs text-gray-400 px-4 py-2 border-b border-gray-700/50">找到多个 Steam 账号，请选择：</p>
              <div class="max-h-48 overflow-y-auto p-2 space-y-1">
                <button
                  v-for="dir in saveDirs"
                  :key="dir"
                  @click="selectSaveDir(dir)"
                  class="w-full flex items-center gap-3 px-3 py-2.5 rounded-lg text-left text-sm text-gray-300 hover:bg-indigo-600/20 hover:text-white transition-all duration-200 group"
                >
                  <UserCircle2 class="w-4 h-4 text-indigo-400 group-hover:text-indigo-300 shrink-0" />
                  <span class="font-mono">{{ steamIdFromPath(dir) }}</span>
                </button>
              </div>
              <div class="px-2 pb-2">
                <button
                  @click="skipSaveDir"
                  class="w-full px-3 py-2 rounded-lg text-xs text-gray-500 hover:text-gray-300 hover:bg-gray-700/40 transition-colors"
                >
                  稍后再选
                </button>
              </div>
            </div>
          </Transition>

          <!-- 未检测到存档：强烈防呆引导 -->
          <Transition name="slide-up">
            <div v-if="saveScanState === 'done' && saveDirs.length === 0 && !saveDir" class="p-5 rounded-xl bg-yellow-500/10 border border-yellow-500/40 shadow-lg shadow-yellow-900/10">
              <div class="flex items-start gap-3">
                <div class="shrink-0 p-1.5 rounded-full bg-yellow-500/15">
                  <AlertCircle class="w-5 h-5 text-yellow-400" />
                </div>
                <div>
                  <p class="text-sm font-semibold text-yellow-200">您似乎还没有运行过游戏</p>
                  <p class="text-xs text-yellow-200/70 mt-1.5 leading-relaxed">
                    系统未能找到存档目录！请先启动《杀戮尖塔2》并建立一个初始存档，然后返回此处重试。
                  </p>
                </div>
              </div>
            </div>
          </Transition>

          <!-- 已选存档目录 -->
          <Transition name="slide-up">
            <div v-if="saveDir" class="flex items-center gap-2 p-3 rounded-lg bg-emerald-900/30 border border-emerald-700/40">
              <CheckCircle class="w-4 h-4 text-emerald-400 shrink-0" />
              <span class="text-sm text-emerald-300 truncate font-mono">{{ saveDir }}</span>
            </div>
          </Transition>

          <!-- 扫描错误 -->
          <Transition name="slide-up">
            <div v-if="saveScanError" class="text-xs text-red-400 px-1">{{ saveScanError }}</div>
          </Transition>

          <!-- 操作按钮 -->
          <div class="flex flex-wrap gap-3 pt-2">
            <button
              v-if="saveScanState === 'idle'"
              @click="scanSaveDir"
              class="flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-sm font-medium transition-all duration-200 active:scale-95"
            >
              <FolderSearch class="w-4 h-4" />
              自动扫描
            </button>

            <button
              v-if="saveScanState === 'done' && saveDirs.length === 0 && !saveDir"
              @click="scanSaveDir"
              class="flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-lg bg-yellow-500/15 hover:bg-yellow-500/25 border border-yellow-500/30 text-yellow-200 text-sm font-medium transition-all duration-200 active:scale-95"
            >
              <RefreshCw class="w-4 h-4" />
              重新扫描
            </button>

            <button
              v-if="saveScanState === 'done' && saveDirs.length === 0 && !saveDir"
              @click="skipSaveDir"
              class="flex-1 flex items-center justify-center gap-2 px-4 py-2.5 rounded-lg bg-gray-800 hover:bg-gray-700 text-gray-400 hover:text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
            >
              稍后再选
            </button>

            <button
              v-if="saveScanState === 'done' && saveDir"
              @click="pickSaveDir"
              class="flex items-center gap-2 px-4 py-2.5 rounded-lg bg-gray-700 hover:bg-gray-600 text-gray-200 text-sm font-medium transition-all duration-200 active:scale-95"
            >
              <FolderOpen class="w-4 h-4" />
              重新选择
            </button>

            <button
              v-if="saveDir"
              @click="confirmSaveDir"
              class="flex items-center gap-2 px-4 py-2.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-sm font-medium transition-all duration-200 active:scale-95"
            >
              完成配置
              <ChevronRight class="w-4 h-4" />
            </button>
          </div>
        </div>
      </Transition>
    </div>
  </div>
</template>
