import { useEffect, useRef, useState, type FormEvent } from 'react'
import {
  ArrowRight,
  BookOpen,
  Check,
  ChevronDown,
  CircleAlert,
  Globe2,
  LoaderCircle,
  Search,
  SlidersHorizontal,
  Sparkles,
  Zap,
} from 'lucide-react'
import { Button } from './ui/button'
import type { FilterConfig, Mode, ModelConfig, SearchData, SearchProgress, Source } from '../types'
import ResultsPanel from './ResultsPanel'

type Props = {
  query: string
  setQuery: (value: string) => void
  mode: Mode
  setMode: (value: Mode) => void
  sources: Source[]
  selectedSources: string[] | null
  setSelectedSources: (value: string[] | null) => void
  model: ModelConfig
  modelReady: boolean
  filter: FilterConfig
  result: SearchData | null
  progress: SearchProgress | null
  searchSourceNames: string[]
  searchedQuery: string
  loading: boolean
  error: string
  onSearch: (value: string) => void
  onNavigate: (page: 'sources' | 'settings' | 'runs') => void
}

const suggestions = ['rust programming', 'distributed systems', 'information retrieval']

export default function SearchPage(props: Props) {
  const {
    query,
    setQuery,
    mode,
    setMode,
    sources,
    selectedSources,
    setSelectedSources,
    model,
    modelReady,
    filter,
    result,
    progress,
    searchSourceNames,
    searchedQuery,
    loading,
    error,
    onSearch,
    onNavigate,
  } = props
  const enabled = sources.filter((source) => source.enabled)
  const chosen =
    selectedSources === null
      ? enabled.map((source) => source.id)
      : selectedSources.filter((id) => enabled.some((source) => source.id === id))
  const hasRun = Boolean(searchedQuery)
  const [sourceOpen, setSourceOpen] = useState(false)
  const sourceRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!sourceOpen) return
    const dismiss = (event: PointerEvent) => {
      if (!sourceRef.current?.contains(event.target as Node)) setSourceOpen(false)
    }
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setSourceOpen(false)
    }
    document.addEventListener('pointerdown', dismiss)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('pointerdown', dismiss)
      document.removeEventListener('keydown', escape)
    }
  }, [sourceOpen])

  function toggle(id: string) {
    const next = chosen.includes(id) ? chosen.filter((value) => value !== id) : [...chosen, id]
    if (!next.length) return
    setSelectedSources(next.length === enabled.length ? null : next)
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    onSearch(query)
  }

  return (
    <main className={`search-page ${hasRun ? 'with-results' : 'empty-search'}`}>
      <div className="search-container">
        <div className="hero-copy">
          <div className="hero-eyebrow">
            <span className="eyebrow-icon">
              <Zap size={14} />
            </span>{' '}
            一个问题，同时搜索多个世界
          </div>
          {hasRun ? (
            <h1>
              搜索结果<span className="hero-punctuation">.</span>
            </h1>
          ) : (
            <h1>
              一次搜索，
              <br />
              <em>找到更多。</em>
            </h1>
          )}
          <p>
            {hasRun
              ? `关于「${searchedQuery}」的搜索结果`
              : '汇集不同来源的线索，把重复的留在身后。你只管提问，剩下的交给 Search Hub。'}
          </p>
        </div>

        <form className="search-box" onSubmit={submit}>
          <Search size={23} strokeWidth={1.9} className="search-box-icon" />
          <input
            autoFocus
            aria-label="搜索内容"
            placeholder="搜索文章、图书、讨论和更多..."
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            maxLength={200}
          />
          <span className="search-key">↵ Enter</span>
          <Button type="submit" disabled={!query.trim() || !chosen.length || loading}>
            {loading ? (
              <LoaderCircle size={18} className="spin" />
            ) : (
              <>
                搜索 <ArrowRight size={18} />
              </>
            )}
          </Button>
        </form>

        <div className="search-controls">
          <div className="source-selector-wrap" ref={sourceRef}>
            <button
              className={`source-selector ${sourceOpen ? 'is-open' : ''}`}
              onClick={() => setSourceOpen(!sourceOpen)}
              aria-expanded={sourceOpen}
            >
              <Globe2 size={16} />
              <span>
                {chosen.length === enabled.length ? '所有搜索源' : `${chosen.length} 个搜索源`}
              </span>
              <ChevronDown size={14} />
            </button>
            {sourceOpen && (
              <div className="source-popover">
                <div className="popover-heading">
                  选择并发搜索的来源{' '}
                  <small>
                    {chosen.length}/{enabled.length}
                  </small>
                </div>
                {enabled.map((source) => (
                  <button
                    key={source.id}
                    onClick={() => toggle(source.id)}
                    className="popover-source"
                  >
                    <span className={`source-avatar ${source.id}`}>
                      {source.name.slice(0, 1).toUpperCase()}
                    </span>
                    <span>{source.name}</span>
                    <span className={`checkbox ${chosen.includes(source.id) ? 'checked' : ''}`}>
                      {chosen.includes(source.id) && <Check size={12} />}
                    </span>
                  </button>
                ))}
                {!enabled.length && <p className="popover-empty">还没有启用的搜索源。</p>}
                <button className="popover-manage" onClick={() => onNavigate('sources')}>
                  管理搜索源 <ArrowRight size={13} />
                </button>
              </div>
            )}
          </div>
          <span className="control-divider" />
          <div className="mode-switch" role="group" aria-label="筛选模式">
            <button className={mode === 'local' ? 'selected' : ''} onClick={() => setMode('local')}>
              <SlidersHorizontal size={15} /> 本地筛选
            </button>
            <button
              className={mode === 'ai' ? 'selected' : ''}
              onClick={() => modelReady && setMode('ai')}
              disabled={!modelReady}
              title={
                !modelReady ? `先在服务端设置 ${model.api_key_env}` : '使用微型 Agent 筛选去重'
              }
            >
              <Sparkles size={15} /> Agent
            </button>
          </div>
          {!modelReady && (
            <button className="model-notice" onClick={() => onNavigate('settings')}>
              <CircleAlert size={14} /> Agent 待配置 <ArrowRight size={13} />
            </button>
          )}
          <span className="parallel-label">
            <Zap size={14} /> 并发搜索
          </span>
        </div>

        {error && (
          <div className="search-error" role="alert">
            <CircleAlert size={17} />
            {error}
          </div>
        )}
        {!hasRun ? (
          <div className="onboarding">
            <div className="suggestion-heading">试试搜索这些内容</div>
            <div className="suggestions">
              {suggestions.map((suggestion) => (
                <button
                  key={suggestion}
                  onClick={() => {
                    setQuery(suggestion)
                    onSearch(suggestion)
                  }}
                >
                  {suggestion} <ArrowRight size={14} />
                </button>
              ))}
            </div>
            <div className="capabilities">
              <div>
                <div className="capability-icon teal">
                  <Zap size={19} />
                </div>
                <strong>多源并发</strong>
                <p>一次查询，多处寻找。来源互不等待。</p>
              </div>
              <div>
                <div className="capability-icon blue">
                  <SlidersHorizontal size={19} />
                </div>
                <strong>更少噪音</strong>
                <p>本地规则过滤、跨源去重，把重点留下。</p>
              </div>
              <div>
                <div className="capability-icon violet">
                  <Sparkles size={19} />
                </div>
                <strong>按需智能</strong>
                <p>可选 Agent 识别语义重复和不相关结果。</p>
              </div>
            </div>
            <div className="home-footnote">
              <BookOpen size={14} /> 当前连接 {enabled.length} 个搜索源 ·{' '}
              {filter.exclude_terms.length + filter.exclude_domains.length} 条自定义过滤规则
            </div>
          </div>
        ) : (
          <ResultsPanel
            result={result}
            progress={progress}
            searchSourceNames={searchSourceNames}
            sources={sources}
            loading={loading}
            filter={filter}
            query={searchedQuery}
            onNavigate={onNavigate}
          />
        )}
      </div>
    </main>
  )
}
