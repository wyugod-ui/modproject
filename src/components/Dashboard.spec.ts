import { describe, it, expect, vi, beforeEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { nextTick } from 'vue'
import Dashboard from './Dashboard.vue'

// Mock Tauri invoke
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
}))

// Mock Tauri dialog
vi.mock('@tauri-apps/plugin-dialog', () => ({
  open: vi.fn(),
}))

// Mock config utils
vi.mock('../utils/config', () => ({
  loadConfig: vi.fn(() => Promise.resolve({ game_dir: 'C:/Games/Slay the Spire 2' })),
  saveConfig: vi.fn(() => Promise.resolve()),
}))

// Mock lucide-vue-next icons (render as simple spans)
vi.mock('lucide-vue-next', () => ({
  ScanLine: { name: 'ScanLine', render: () => null },
  FolderOpen: { name: 'FolderOpen', render: () => null },
  RefreshCw: { name: 'RefreshCw', render: () => null },
  Zap: { name: 'Zap', render: () => null },
  Trash2: { name: 'Trash2', render: () => null },
  Flame: { name: 'Flame', render: () => null },
  Package: { name: 'Package', render: () => null },
  CheckCircle2: { name: 'CheckCircle2', render: () => null },
  Clock: { name: 'Clock', render: () => null },
  ChevronDown: { name: 'ChevronDown', render: () => null },
  AlertTriangle: { name: 'AlertTriangle', render: () => null },
  Settings: { name: 'Settings', render: () => null },
  ToggleLeft: { name: 'ToggleLeft', render: () => null },
  ToggleRight: { name: 'ToggleRight', render: () => null },
}))

import { invoke } from '@tauri-apps/api/core'

describe('Dashboard.vue', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  // Helper: mount with Transition stubbed (jsdom doesn't run CSS transitions)
  function mountDashboard() {
    return mount(Dashboard, {
      global: {
        stubs: {
          Transition: {
            props: ['name'],
            template: '<div><slot /></div>',
          },
          TransitionGroup: {
            props: ['name', 'tag'],
            template: '<component :is="tag || \'div\'"><slot /></component>',
          },
        },
      },
    })
  }

  it('renders empty state when no mods', async () => {
    vi.mocked(invoke).mockResolvedValue([])

    const wrapper = mount(Dashboard)
    await flushPromises()

    expect(wrapper.text()).toContain('暂无 Mod')
    expect(wrapper.text()).toContain('0 个 Mod')
  })

  it('renders mod list with correct fields', async () => {
    const mockMods = [
      {
        manifest_id: 'test-mod-1',
        name: 'Test Mod One',
        author: 'Author A',
        version: '1.0.0',
        description: 'A test mod',
        has_dll: true,
        has_pck: false,
        affects_gameplay: true,
        folder_name: 'test-mod-1',
        is_active: true,
      },
      {
        manifest_id: 'test-mod-2',
        name: 'Test Mod Two',
        author: 'Author B',
        version: '2.0.0',
        description: '',
        has_dll: false,
        has_pck: true,
        affects_gameplay: false,
        folder_name: 'test-mod-2',
        is_active: false,
      },
    ]

    vi.mocked(invoke).mockResolvedValue(mockMods)

    const wrapper = mount(Dashboard)
    await flushPromises()

    // Check mod names rendered
    expect(wrapper.text()).toContain('Test Mod One')
    expect(wrapper.text()).toContain('Test Mod Two')

    // Check version display
    expect(wrapper.text()).toContain('1.0.0')
    expect(wrapper.text()).toContain('2.0.0')

    // Check mod count
    expect(wrapper.text()).toContain('2 个 Mod')
  })

  it('shows correct active/inactive badges', async () => {
    const mockMods = [
      {
        manifest_id: 'active-mod',
        name: 'Active Mod',
        has_dll: false,
        has_pck: false,
        affects_gameplay: false,
        folder_name: 'active-mod',
        is_active: true,
      },
      {
        manifest_id: 'inactive-mod',
        name: 'Inactive Mod',
        has_dll: false,
        has_pck: false,
        affects_gameplay: false,
        folder_name: 'inactive-mod',
        is_active: false,
      },
    ]

    vi.mocked(invoke).mockResolvedValue(mockMods)

    const wrapper = mount(Dashboard)
    await flushPromises()

    const badges = wrapper.findAll('.rounded-full')
    const badgeTexts = badges.map(b => b.text())

    expect(badgeTexts.some(t => t.includes('已激活'))).toBe(true)
    expect(badgeTexts.some(t => t.includes('未激活'))).toBe(true)
  })

  it('toggles selection on checkbox click', async () => {
    const mockMods = [
      {
        manifest_id: 'mod-1',
        name: 'Mod One',
        has_dll: false,
        has_pck: false,
        affects_gameplay: false,
        folder_name: 'mod-1',
        is_active: false,
      },
    ]

    vi.mocked(invoke).mockResolvedValue(mockMods)

    const wrapper = mount(Dashboard)
    await flushPromises()

    // Initially no selection
    expect(wrapper.text()).not.toContain('已选')

    // Click checkbox
    const checkbox = wrapper.find('input[type="checkbox"]')
    await checkbox.setValue(true)
    await nextTick()

    // Selection bar should appear
    expect(wrapper.text()).toContain('已选')
    expect(wrapper.text()).toContain('1')
  })

  it('expands mod details on click', async () => {
    const mockMods = [
      {
        manifest_id: 'expand-mod',
        name: 'Expandable Mod',
        author: 'Test Author',
        version: '1.0.0',
        description: 'Test description',
        has_dll: true,
        has_pck: false,
        affects_gameplay: false,
        folder_name: 'expand-mod',
        is_active: false,
      },
    ]

    vi.mocked(invoke).mockResolvedValue(mockMods)

    const wrapper = mountDashboard()
    await flushPromises()

    // Initially details not visible
    expect(wrapper.text()).not.toContain('Test Author')

    // Click on the card body to expand
    const cardBody = wrapper.find('.cursor-pointer')
    await cardBody.trigger('click')
    await flushPromises()

    // Details should now be visible
    expect(wrapper.text()).toContain('Test Author')
    expect(wrapper.text()).toContain('Test description')
    expect(wrapper.text()).toContain('代码修改')
  })

  it('shows correct tags for mod properties', async () => {
    const mockMods = [
      {
        manifest_id: 'tagged-mod',
        name: 'Tagged Mod',
        has_dll: true,
        has_pck: true,
        affects_gameplay: true,
        folder_name: 'tagged-mod',
        is_active: false,
      },
    ]

    vi.mocked(invoke).mockResolvedValue(mockMods)

    const wrapper = mountDashboard()
    await flushPromises()

    // Expand to see tags
    const cardBody = wrapper.find('.cursor-pointer')
    await cardBody.trigger('click')
    await flushPromises()

    expect(wrapper.text()).toContain('代码修改')
    expect(wrapper.text()).toContain('资源包修改')
    expect(wrapper.text()).toContain('平衡改变')
  })

  it('calls get_mods_list with game_dir on mount', async () => {
    vi.mocked(invoke).mockResolvedValue([])

    mount(Dashboard)
    await flushPromises()

    expect(invoke).toHaveBeenCalledWith('get_mods_list', {
      gameDir: 'C:/Games/Slay the Spire 2',
    })
  })
})