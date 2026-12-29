import type { RunTrace, Source } from '../types'

const stageLabels: Record<string, string> = {
  source: '来源请求',
  rank: '本地排序',
  local_filter: '本地筛选与去重',
  agent_plan: 'Agent · 制定准则',
  agent_decision: 'Agent · 筛选去重',
  agent: 'Agent · 回退本地结果',
  output: '输出结果',
}

export default function RunTimeline({ trace, sources }: { trace: RunTrace; sources: Source[] }) {
  return (
    <div className="run-trace">
      <div className="trace-total">
        <span>服务处理总耗时</span>
        <strong>{trace.total_ms} ms</strong>
      </div>
      {trace.events.map((event, index) => {
        const label = event.source_id
          ? sources.find((source) => source.id === event.source_id)?.name || event.source_id
          : stageLabels[event.step] || event.step
        const total = Math.max(trace.total_ms, 1)
        return (
          <div className="trace-event" key={`${event.step}-${event.source_id || index}`}>
            <div className="trace-event-heading">
              <span className={`trace-status ${event.status}`} />
              <strong>{label}</strong>
              <time>{event.duration_ms} ms</time>
            </div>
            <div
              className="trace-track"
              aria-label={`${label}：第 ${event.started_ms} 毫秒开始，耗时 ${event.duration_ms} 毫秒`}
            >
              <span
                className={event.status}
                style={{
                  left: `${Math.min(99, (event.started_ms / total) * 100)}%`,
                  width: `${Math.min(100 - Math.min(99, (event.started_ms / total) * 100), Math.max(1, (event.duration_ms / total) * 100))}%`,
                }}
              />
            </div>
            <small>
              +{event.started_ms} ms · {event.input} → {event.output} 条
              {event.message ? ` · ${event.message}` : ''}
            </small>
          </div>
        )
      })}
    </div>
  )
}
