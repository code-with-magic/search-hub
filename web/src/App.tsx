import { lazy, Suspense, useEffect, useState } from 'react'
import {
  ArrowUpRight,
  BookOpen,
  Clock3,
  Globe2,
  Search,
  Settings2,
  Terminal,
  X,
} from 'lucide-react'
import { jsonRequest, request } from './api'
import SearchPage from './components/SearchPage'
import RunsPage from './components/RunsPage'
const SourcesPage = lazy(() => import('./components/SourcesPage'))
import SettingsPage from './components/SettingsPage'
import DispatcherPage from './components/DispatcherPage'
import type {
  FilterConfig,
  Mode,
  ModelConfig,
  Page,
  SearchData,
  SearchProgress,
  Source,
} from './types'

const defaultFilter: FilterConfig = {
  exclude_terms: [],
  exclude_domains: [],
  dedupe_titles: true,
  title_similarity: 0.84,
}
const defaultModel: ModelConfig = {
  base_url: 'https://api.openai.com/v1/',
  model: 'gpt-4o-mini',
  api_key_env: 'OPENAI_API_KEY',
}

const tabs = [
  { id: 'search' as const, label: '搜索', icon: Search },
  { id: 'sources' as const, label: '搜索源', icon: Globe2 },
  { id: 'runs' as const, label: '运行日志', icon: Clock3 },
  { id: 'settings' as const, label: '筛选与模型', icon: Settings2 },
  { id: 'integrations' as const, label: 'CLI / MCP', icon: Terminal },
]

export default function App() {
  const [page, setPage] = useState<Page>('search')
  const [sources, setSources] = useState<Source[]>([])
  const [filter, setFilter] = useState<FilterConfig>(defaultFilter)
  const [model, setModel] = useState<ModelConfig>(defaultModel)
  const [modelReady, setModelReady] = useState(false)
  const [query, setQuery] = useState('')
  const [mode, setMode] = useState<Mode>('local')
  const [selectedSources, setSelectedSources] = useState<string[] | null>(null)
  const [result, setResult] = useState<SearchData | null>(null)
  const [progress, setProgress] = useState<SearchProgress | null>(null)
  const [searchSourceNames, setSearchSourceNames] = useState<string[]>([])
  const [searchedQuery, setSearchedQuery] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [sourceDraftDirty, setSourceDraftDirty] = useState(false)

  useEffect(() => {
    Promise.all([
      request<Source[]>('/api/sources'),
      request<FilterConfig>('/api/filter'),
      request<ModelConfig>('/api/model'),
    ])
      .then(([sources, filter, model]) => {
        setSources(sources)
        setFilter(filter)
        setModel(model)
      })
      .catch((reason) => setError((reason as Error).message))
    request<{ ready: boolean }>('/api/model/status')
      .then((status) => setModelReady(status.ready))
      .catch(() => setModelReady(false))
  }, [])

  function navigate(next: Page) {
    if (
      page === 'sources' &&
      next !== 'sources' &&
      sourceDraftDirty &&
      !window.confirm('当前来源有未保存的修改。确定离开吗？')
    )
      return
    setPage(next)
    setError('')
  }

  function changeMode(next: Mode) {
    setMode(next)
    setResult(null)
    setSearchedQuery('')
  }

  function changeSources(next: string[] | null) {
    setSelectedSources(next)
    setResult(null)
    setSearchedQuery('')
  }

  async function toggleSource(source: Source) {
    try {
      await request(`/api/sources/${source.id}`, jsonRequest('PATCH', { enabled: !source.enabled }))
      setSources((items) =>
        items.map((item) => (item.id === source.id ? { ...item, enabled: !item.enabled } : item)),
      )
      setSelectedSources(null)
      setResult(null)
      setSearchedQuery('')
    } catch (reason) {
      setError((reason as Error).message)
      throw reason
    }
  }

  async function addSource(input: {
    name: string
    kind: 'http' | 'cli' | 'mcp'
    endpoint: string
    command: string
    args: string[]
    tool: string
    description: string
    max_results: number
  }) {
    const created = await request<{ id: string }>('/api/sources', jsonRequest('POST', input))
    setSources(await request<Source[]>('/api/sources'))
    setSelectedSources(null)
    setResult(null)
    setSearchedQuery('')
    return created
  }

  async function updateSource(
    source: Source,
    input: Pick<Source, 'name' | 'kind' | 'endpoint' | 'command' | 'args' | 'tool'>,
  ) {
    await request(`/api/sources/${source.id}`, jsonRequest('PUT', input))
    setSources(await request<Source[]>('/api/sources'))
    setResult(null)
    setSearchedQuery('')
  }

  async function removeSource(source: Source) {
    try {
      await request(`/api/sources/${source.id}`, { method: 'DELETE' })
      setSources((items) => items.filter((item) => item.id !== source.id))
      setSelectedSources(null)
      setResult(null)
      setSearchedQuery('')
    } catch (reason) {
      setError((reason as Error).message)
      throw reason
    }
  }

  async function saveFilter(value: FilterConfig) {
    await request('/api/filter', jsonRequest('PUT', value))
    setFilter(value)
    setResult(null)
    setSearchedQuery('')
  }

  async function saveModel(value: ModelConfig) {
    await request('/api/model', jsonRequest('PUT', value))
    setModel(value)
    setResult(null)
    setSearchedQuery('')
    const ready = (await request<{ ready: boolean }>('/api/model/status')).ready
    setModelReady(ready)
    if (!ready) setMode('local')
  }

  async function search(value: string) {
    const text = value.trim()
    if (!text || loading) return
    const enabled = sources.filter((source) => source.enabled)
    const selected =
      selectedSources?.filter((id) => enabled.some((source) => source.id === id)) ||
      enabled.map((source) => source.id)
    if (!selected.length) {
      setError('请先启用至少一个搜索源。')
      return
    }
    setSearchedQuery(text)
    setSearchSourceNames(
      enabled.filter((source) => selected.includes(source.id)).map((source) => source.name),
    )
    setQuery(text)
    setLoading(true)
    setError('')
    setResult(null)
    setProgress(null)
    try {
      const params = new URLSearchParams({ q: text, mode, limit: '30' })
      if (selected.length !== enabled.length) params.set('sources', selected.join(','))
      const response = await fetch(`/api/search/stream?${params}`)
      if (!response.ok || !response.body) throw new Error(`搜索请求失败 (${response.status})`)
      const reader = response.body.getReader()
      const decoder = new TextDecoder()
      let pending = ''
      let complete = false
      const handle = (line: string) => {
        const event = JSON.parse(line) as
          | ({ type: 'progress' } & SearchProgress)
          | { type: 'complete'; result: SearchData }
          | { type: 'error'; error: string }
        if (event.type === 'progress') setProgress(event)
        if (event.type === 'complete') {
          setResult(event.result)
          complete = true
        }
        if (event.type === 'error') throw new Error(event.error)
      }
      try {
        while (true) {
          const { value, done } = await reader.read()
          pending += decoder.decode(value, { stream: !done })
          const lines = pending.split('\n')
          pending = lines.pop() || ''
          for (const line of lines) if (line.trim()) handle(line)
          if (done) break
        }
        if (pending.trim()) handle(pending)
        if (!complete) throw new Error('搜索连接提前中断，结果尚未完成。')
      } finally {
        reader.releaseLock()
      }
    } catch (reason) {
      setError((reason as Error).message)
    } finally {
      setLoading(false)
      setProgress(null)
    }
  }

  return (
    <div className="app-shell">
      <header className="site-header">
        <div className="header-inner">
          <button className="brand" onClick={() => navigate('search')} aria-label="Search Hub 首页">
            <span className="brand-symbol">
              <Search size={19} strokeWidth={2.5} />
            </span>
            <span>
              search<span className="brand-accent">hub</span>
              <span className="brand-period">.</span>
            </span>
          </button>
          <nav aria-label="主导航">
            {tabs.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                className={page === id ? 'nav-active' : ''}
                onClick={() => navigate(id)}
              >
                <Icon size={16} />
                <span>{label}</span>
              </button>
            ))}
          </nav>
          <div className="header-status">
            <span className="online-indicator" />
            <span>{sources.filter((source) => source.enabled).length} 个来源已启用</span>
          </div>
        </div>
      </header>
      {error && page !== 'search' && (
        <div className="global-error" role="alert">
          {error}
          <button onClick={() => setError('')} title="关闭错误">
            <X size={16} />
          </button>
        </div>
      )}
      {page === 'search' ? (
        <SearchPage
          query={query}
          setQuery={setQuery}
          mode={mode}
          setMode={changeMode}
          sources={sources}
          selectedSources={selectedSources}
          setSelectedSources={changeSources}
          model={model}
          modelReady={modelReady}
          filter={filter}
          result={result}
          progress={progress}
          searchSourceNames={searchSourceNames}
          searchedQuery={searchedQuery}
          loading={loading}
          error={error}
          onSearch={search}
          onNavigate={navigate}
        />
      ) : page === 'sources' ? (
        <Suspense fallback={<main className="page-wrap">正在加载搜索源编辑器…</main>}>
          <SourcesPage
            sources={sources}
            onToggle={toggleSource}
            onAdd={addSource}
            onUpdate={updateSource}
            onRemove={removeSource}
            onDirtyChange={setSourceDraftDirty}
          />
        </Suspense>
      ) : page === 'runs' ? (
        <RunsPage sources={sources} />
      ) : page === 'settings' ? (
        <SettingsPage
          filter={filter}
          model={model}
          modelReady={modelReady}
          onSaveFilter={saveFilter}
          onSaveModel={saveModel}
        />
      ) : (
        <DispatcherPage sources={sources} />
      )}
      <footer className="site-footer">
        <div>
          <span className="footer-brand">searchhub.</span>
          <span>一个查询，多个答案。</span>
        </div>
        <a
          href="https://app.devin.ai/sessions/b7b63e17fa6f4fcebf10d0e372a6427d"
          target="_blank"
          rel="noopener noreferrer"
        >
          反馈与改进 <ArrowUpRight size={14} />
        </a>
      </footer>
    </div>
  )
}
