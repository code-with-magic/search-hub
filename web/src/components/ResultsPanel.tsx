import { useEffect, useState } from 'react'
import {
  ArrowRight,
  ArrowUpRight,
  Check,
  ChevronDown,
  Clipboard,
  FileDown,
  Globe2,
  Layers3,
  LoaderCircle,
  SlidersHorizontal,
  Sparkles,
} from 'lucide-react'
import type { FilterConfig, Hit, OutputFormat, SearchData, SearchProgress, Source } from '../types'
import RunTimeline from './RunTimeline'

const formatLabel: Record<OutputFormat, string> = {
  json: 'JSON',
  markdown: 'Markdown',
  text: '纯文本',
}

function formatResults(result: SearchData, format: OutputFormat) {
  if (format === 'json') return JSON.stringify(result, null, 2)
  if (format === 'markdown')
    return result.results
      .map(
        (hit, index) =>
          `${index + 1}. [${hit.title.replaceAll('[', '\\[').replaceAll(']', '\\]')}](${hit.url})\n   ${hit.snippet}`,
      )
      .join('\n\n')
  return result.results
    .map((hit, index) => `${index + 1}. ${hit.title}\n${hit.url}\n${hit.snippet}`)
    .join('\n\n')
}

function ResultCard({ hit, source }: { hit: Hit; source?: Source }) {
  let domain = hit.url
  try {
    domain = new URL(hit.url).hostname.replace(/^www\./, '')
  } catch {
    /* Keep original URL */
  }
  return (
    <article className="result-card">
      <div className="result-meta">
        <span className="result-source-mark">{source?.name.slice(0, 1).toUpperCase() || 'S'}</span>
        <span>{source?.name || hit.source}</span>
        <span className="meta-dot">·</span>
        <span className="result-domain">{domain}</span>
      </div>
      <a href={hit.url} target="_blank" rel="noopener noreferrer" className="result-title">
        {hit.title}
        <ArrowUpRight size={17} />
      </a>
      <p>{hit.snippet || '暂无内容摘要，点击标题查看完整内容。'}</p>
    </article>
  )
}

type Props = {
  result: SearchData | null
  progress: SearchProgress | null
  searchSourceNames: string[]
  sources: Source[]
  filter: FilterConfig
  query: string
  loading: boolean
  onNavigate: (page: 'sources' | 'settings' | 'runs') => void
}

export default function ResultsPanel({
  result,
  progress,
  searchSourceNames,
  sources,
  filter,
  query,
  loading,
  onNavigate,
}: Props) {
  const [source, setSource] = useState('all')
  const [format, setFormat] = useState<OutputFormat>('json')
  const [copied, setCopied] = useState(false)
  useEffect(() => setSource('all'), [result])
  const visible = result?.results.filter((hit) => source === 'all' || hit.source === source) || []
  const preview = !result && loading ? progress?.results || [] : []
  const loadingLabel =
    searchSourceNames.length === 1
      ? `正在搜索 ${searchSourceNames[0]}...`
      : `正在搜索 ${searchSourceNames.length} 个来源...`
  const sourceCounts = sources
    .map((item) => ({
      ...item,
      count: result?.results.filter((hit) => hit.source === item.id).length || 0,
    }))
    .filter((item) => item.count)

  async function copy() {
    if (!result) return
    await navigator.clipboard.writeText(formatResults(result, format))
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }

  return (
    <div className="results-layout" id="results">
      <section className="result-main" aria-label="搜索结果">
        <div className="result-heading">
          <div>
            <div className="section-eyebrow">SEARCH RESULTS</div>
            <h2>{loading && !result ? loadingLabel : `${result?.results.length ?? 0} 条结果`}</h2>
            <p>
              {loading && !result
                ? `${progress?.completed || 0}/${progress?.total || searchSourceNames.length} 个来源已完成 · 当前为临时结果，最终筛选仍在进行`
                : `关于「${query}」的筛选结果`}
            </p>
          </div>
          {result && (
            <span className="result-mode">
              <span /> {result.mode === 'ai' ? 'Agent 已筛选' : '本地筛选'}
            </span>
          )}
        </div>
        {result?.warnings.map((warning, index) => (
          <div className="result-warning" key={index}>
            {warning}
          </div>
        ))}
        {result && (
          <div className="result-tabs">
            <button className={source === 'all' ? 'active' : ''} onClick={() => setSource('all')}>
              全部 <span>{result.results.length}</span>
            </button>
            {sourceCounts.map((item) => (
              <button
                key={item.id}
                className={source === item.id ? 'active' : ''}
                onClick={() => setSource(item.id)}
              >
                {item.name} <span>{item.count}</span>
              </button>
            ))}
          </div>
        )}
        {loading && !result ? (
          <div aria-live="polite">
            {preview.length ? (
              <div className="result-list">
                {preview.map((hit, index) => (
                  <ResultCard
                    hit={hit}
                    source={sources.find((item) => item.id === hit.source)}
                    key={`${hit.url}-${index}`}
                  />
                ))}
              </div>
            ) : null}
            <div className="loading-results" aria-label="其他来源仍在检索">
              <LoaderCircle size={18} className="spin" />
              <span>
                {progress
                  ? progress.completed === progress.total
                    ? '来源已完成，正在进行最终筛选…'
                    : '其他来源仍在检索，结果可能变化…'
                  : '正在并发检索与去重...'}
              </span>
            </div>
          </div>
        ) : result && visible.length ? (
          <div className="result-list">
            {visible.map((hit, index) => (
              <ResultCard
                hit={hit}
                source={sources.find((item) => item.id === hit.source)}
                key={`${hit.url}-${index}`}
              />
            ))}
          </div>
        ) : (
          <div className="empty-results">
            <Globe2 size={30} />
            <strong>暂时没有符合条件的结果</strong>
            <p>试试换个关键词，或者放宽过滤规则。</p>
            <button onClick={() => onNavigate('settings')}>
              查看过滤规则 <ArrowRight size={14} />
            </button>
          </div>
        )}
      </section>

      <aside className="result-aside" aria-label="本次搜索详情">
        <div className="insight-card">
          <div className="insight-heading">
            <div className="insight-icon">
              <Layers3 size={18} />
            </div>
            <div>
              <strong>本次搜索</strong>
              <small>SEARCH OVERVIEW</small>
            </div>
          </div>
          {result ? (
            <>
              <div className="insight-stat">
                <strong>{result.stats.fetched}</strong>
                <span>原始结果</span>
              </div>
              <div className="stat-bar">
                <span
                  style={{
                    width: `${Math.max(3, result.stats.fetched ? (result.results.length / result.stats.fetched) * 100 : 0)}%`,
                  }}
                />
              </div>
              <div className="insight-rows">
                <div>
                  <span>关键词 / 域名排除</span>
                  <strong>{result.stats.excluded}</strong>
                </div>
                <div>
                  <span>重复内容合并</span>
                  <strong>
                    {result.stats.url_duplicates +
                      result.stats.title_duplicates +
                      result.stats.agent_removed}
                  </strong>
                </div>
                <div className="final-row">
                  <span>显示结果</span>
                  <strong>{result.results.length}</strong>
                </div>
                {result.stats.fetched -
                  result.stats.excluded -
                  result.stats.url_duplicates -
                  result.stats.title_duplicates -
                  result.stats.agent_removed >
                  result.results.length && (
                  <div>
                    <span>其余结果未展示（最多 30 条）</span>
                    <strong>
                      {result.stats.fetched -
                        result.stats.excluded -
                        result.stats.url_duplicates -
                        result.stats.title_duplicates -
                        result.stats.agent_removed -
                        result.results.length}
                    </strong>
                  </div>
                )}
              </div>
            </>
          ) : (
            <div className="insight-pending">等待搜索完成...</div>
          )}
        </div>
        {result?.agent && (
          <div className="agent-insight">
            <Sparkles size={18} />
            <div>
              <strong>Agent 的判断</strong>
              <p>{result.agent.reason || '已完成相关性判断与语义去重。'}</p>
              <details>
                <summary>
                  查看筛选依据 <ChevronDown size={13} />
                </summary>
                <ul>
                  {result.agent.criteria.map((criterion, index) => (
                    <li key={index}>{criterion}</li>
                  ))}
                </ul>
              </details>
            </div>
          </div>
        )}
        {result && (
          <details className="detail-card">
            <summary>
              <SlidersHorizontal size={16} /> 运行详情 <ChevronDown size={15} />
            </summary>
            <div className="detail-content">
              <RunTimeline trace={result.trace} sources={sources} />
              <button onClick={() => onNavigate('runs')}>
                查看历史日志 <ArrowRight size={13} />
              </button>
            </div>
          </details>
        )}
        {result && (
          <details className="detail-card export-card">
            <summary>
              <FileDown size={16} /> 导出结果 <ChevronDown size={15} />
            </summary>
            <div className="export-content">
              <label htmlFor="export-format">输出格式</label>
              <select
                id="export-format"
                value={format}
                onChange={(event) => setFormat(event.target.value as OutputFormat)}
              >
                {(Object.keys(formatLabel) as OutputFormat[]).map((key) => (
                  <option key={key} value={key}>
                    {formatLabel[key]}
                  </option>
                ))}
              </select>
              <button onClick={copy}>
                {copied ? <Check size={15} /> : <Clipboard size={15} />}
                {copied ? '已复制到剪贴板' : '复制结果'}
              </button>
            </div>
          </details>
        )}
        <div className="aside-note">
          <SlidersHorizontal size={14} /> 当前应用{' '}
          {filter.exclude_terms.length + filter.exclude_domains.length} 条自定义过滤规则
        </div>
      </aside>
    </div>
  )
}
