<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { loadConfig } from './utils/config'
import SetupWizard from './components/SetupWizard.vue'
import Dashboard from './components/Dashboard.vue'

// 'loading' | 'setup' | 'dashboard'
const appState = ref<'loading' | 'setup' | 'dashboard'>('loading')

onMounted(async () => {
  try {
    const config = await loadConfig()
    if (!config.game_dir || !config.save_dir) {
      appState.value = 'setup'
    } else {
      appState.value = 'dashboard'
    }
  } catch (e) {
    console.error('加载配置失败:', e)
    appState.value = 'setup'
  }
})

function onSetupDone() {
  appState.value = 'dashboard'
}
</script>

<template>
  <div class="h-screen w-screen bg-gray-950 text-gray-100 overflow-hidden">
    <!-- 加载中 -->
    <Transition name="fade">
      <div
        v-if="appState === 'loading'"
        class="h-full flex items-center justify-center"
      >
        <div class="flex flex-col items-center gap-4">
          <div class="w-10 h-10 border-2 border-indigo-500 border-t-transparent rounded-full animate-spin" />
          <span class="text-gray-400 text-sm tracking-widest uppercase">Loading</span>
        </div>
      </div>
    </Transition>

    <!-- 首次引导 -->
    <Transition name="fade">
      <SetupWizard
        v-if="appState === 'setup'"
        @done="onSetupDone"
      />
    </Transition>

    <!-- 主界面 -->
    <Transition name="fade">
      <Dashboard v-if="appState === 'dashboard'" />
    </Transition>
  </div>
</template>
