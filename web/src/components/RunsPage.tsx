import { useEffect, useState } from 'react'
import { ArrowUpRight, Clock3, LoaderCircle } from 'lucide-react'
import { request } from '../api'
import type { RunSummary, SearchData, Source } from '../types'
import RunTimeline from './RunTimeline'

type Props = { sources: Source[] }
export default function RunsPage({ sources }: Props) {
  const [runs, setRuns] = useState<RunSummary[]>([])
  const [selected, setSelected] = useState<SearchData | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  useEffect(() => {
    request<RunSummary[]>('/api/runs?limit=30')
      .then((history) => {
        setRuns(history)
        if (history.length)
          return request<SearchData>(`/api/runs/${encodeURIComponent(history[0].id)}`).then(
            setSelected,
          )
      })
      .catch((reason) => setError((reason as Error).message))
      .finally(() => setLoading(false))
  }, [])
  async function open(id: string) {
    setLoading(true)
    setError('')
    try {
      setSelected(await request<SearchData>(`/api/runs/${encodeURIComponent(id)}`))
    } catch (reason) {
      setError((reason as Error).message)
    } finally {
      setLoading(false)
    }
  }
  return (
    <main className="page-wrap runs-page">
      <div className="page-intro">
        <div className="eyebrow">SEARCH / HISTORY</div>
        <h1>运行日志</h1>
        <p>最近 30 次搜索保存在本机 SQLite。点击记录回看来源延迟、筛选与模型处理耗时。</p>
      </div>
      {error && (
        <p className="form-error" role="alert">
          {error}
        </p>
      )}
      <div className="runs-grid">
        <section className="config-panel">
          <div className="config-panel-title">
            <div>
              <strong>搜索记录</strong>
              <small>按执行时间倒序</small>
            </div>
            <span className="panel-pill">{runs.length} 条</span>
          </div>
          {runs.length ? (
            runs.map((run) => (
              <button
                className={`run-list-row ${selected?.trace.id === run.id ? 'selected' : ''}`}
                key={run.id}
                onClick={() => void open(run.id)}
              >
                <span>
                  <strong>{run.query}</strong>
                  <small>
                    {new Date(run.started_at_ms).toLocaleString()} ·{' '}
                    {run.mode === 'ai' ? 'Agent' : '本地'}
                  </small>
                </span>
                <time>{run.total_ms} ms</time>
              </button>
            ))
          ) : (
            <div className="runs-empty">
              {loading ? '读取记录中…' : '还没有搜索记录，搜索一次后就会出现在这里。'}
            </div>
          )}
        </section>
        <section className="config-panel run-detail">
          <div className="config-panel-title">
            <div>
              <strong>执行回溯</strong>
              <small>同一次搜索的并发来源与处理阶段</small>
            </div>
            {loading && <LoaderCircle size={16} className="spin" />}
          </div>
          {selected ? (
            <div className="run-detail-content">
              <h2>{selected.query}</h2>
              <p>
                {new Date(selected.trace.started_at_ms).toLocaleString()} ·{' '}
                {selected.results.length} 条结果 ·{' '}
                {selected.mode === 'ai' ? 'Agent 处理' : '本地筛选'}
              </p>
              <RunTimeline trace={selected.trace} sources={sources} />
              {selected.warnings.map((warning, index) => (
                <p className="run-warning" key={index}>
                  {warning}
                </p>
              ))}
              <details className="run-results">
                <summary>查看本次结果 ({selected.results.length})</summary>
                {selected.results.map((hit, index) => (
                  <a
                    key={`${hit.url}-${index}`}
                    href={hit.url}
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    {hit.title} <ArrowUpRight size={13} />
                  </a>
                ))}
              </details>
            </div>
          ) : (
            <div className="runs-empty">
              <Clock3 size={25} />
              选择一条记录查看执行过程。
            </div>
          )}
        </section>
      </div>
    </main>
  )
}
