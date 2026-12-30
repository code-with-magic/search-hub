export type Source = {
  id: string
  name: string
  description: string
  enabled: boolean
  endpoint: string
  kind: 'http' | 'cli' | 'mcp'
  command: string
  args: string[]
  tool: string
  max_results: number
}

export type Hit = {
  title: string
  url: string
  snippet: string
  source: string
  score: number
}

export type FilterConfig = {
  exclude_terms: string[]
  exclude_domains: string[]
  dedupe_titles: boolean
  title_similarity: number
}

export type ModelConfig = {
  base_url: string
  model: string
  api_key_env: string
}

export type TraceEvent = {
  step: string
  source_id: string | null
  status: 'ok' | 'error' | 'fallback'
  started_ms: number
  duration_ms: number
  input: number
  output: number
  message: string | null
}

export type RunTrace = {
  id: string
  started_at_ms: number
  total_ms: number
  events: TraceEvent[]
}

export type RunSummary = {
  id: string
  query: string
  mode: string
  started_at_ms: number
  total_ms: number
  results: number
}

export type SearchData = {
  query: string
  results: Hit[]
  warnings: string[]
  mode: 'local' | 'ai'
  stats: {
    fetched: number
    excluded: number
    url_duplicates: number
    title_duplicates: number
    agent_removed: number
    kept: number
  }
  trace: RunTrace
  agent: null | {
    criteria: string[]
    reason: string
    duplicate_groups: number[][]
  }
}

export type SourceTestStatus = {
  ok: boolean
  tested_at_ms: number
  duration_ms: number
  count: number
  examples: string[]
  error: string | null
}

export type SearchProgress = {
  completed: number
  total: number
  source_id: string
  results: Hit[]
  warnings: string[]
}

export type Page = 'search' | 'sources' | 'settings' | 'integrations' | 'runs'
export type Mode = 'local' | 'ai'
export type OutputFormat = 'json' | 'markdown' | 'text'
