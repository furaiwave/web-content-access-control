import { errorText } from './errors'
import { router } from './router'
import { setToken, token } from './session'

export interface Category {
  id: number
  name: string
}

export type RuleKind = 'domain' | 'keyword' | 'url_prefix'
export type RuleAction = 'allow' | 'block'

export interface Rule {
  id: number
  kind: RuleKind
  pattern: string
  action: RuleAction
  category_id: number | null
  category: string | null
  enabled: boolean
}

export type Mode = 'blocklist' | 'allowlist'

export interface Group {
  id: number
  name: string
  mode: Mode
  is_default: boolean
  category_ids: number[]
}

export interface Client {
  id: number
  name: string
  ip: string
  group_id: number | null
}

export interface LogEntry {
  id: number
  ts: number
  client_ip: string | null
  client_name: string | null
  group_name: string
  url: string
  allowed: boolean
  reason: string
  category: string | null
}

export interface Stats {
  total: number
  blocked: number
  rules: number
  clients: number
  top_blocked: { host: string; count: number }[]
}

export interface CheckResult {
  allowed: boolean
  reason: string
  url: string
  rule_pattern: string | null
  category: string | null
  group: string
  client: string | null
}

export const REASONS: Record<string, string> = {
  allow_rule: 'Дозволяюче правило',
  block_rule: 'Блокуюче правило',
  not_in_allowlist: 'Немає в білому списку',
  default: 'Немає відповідних правил',
}

export const KINDS: Record<RuleKind, string> = {
  domain: 'Домен',
  keyword: 'Ключове слово',
  url_prefix: 'Префікс URL',
}

export async function api<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  let response: Response
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: {
        'content-type': 'application/json',
        ...(token.value && { authorization: `Bearer ${token.value}` }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch {
    throw new Error('Немає зв’язку з сервером')
  }
  if (response.status === 401 && path !== '/auth/login') {
    setToken(null)
    await router.push('/login')
  }
  const text = await response.text()
  let data: unknown
  try {
    data = text ? JSON.parse(text) : undefined
  } catch {
    data = undefined
  }
  if (!response.ok) {
    const message = (data as { error?: string } | undefined)?.error
    throw new Error(errorText(message, response.status))
  }
  return data as T
}
